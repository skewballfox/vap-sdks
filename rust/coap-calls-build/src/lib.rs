//! Generates Rust code from a protobuf contract, in a build script. `protoc` is not needed.
//!
//! - **Messages** come from [`micropb_gen`]. Their sizes come from the
//!   [Protovalidate](https://github.com/bufbuild/protovalidate) limits in the contract, so nobody writes them twice.
//! - **Calls** become types with `coap_calls::Method`. The CoAP options of each method are encoded here, once.
//!
//! How a stream delivers its messages comes from the options in `calls/v1alpha1/delivery.proto`. A contract without
//! them also works: then every stream is reliable. The example `thermostat` in this repository is a small contract.
//!
//! ```no_run
//! coap_calls_build::Builder::new(coap_calls_build::Containers::Heapless)
//!     .include("proto")
//!     .compile(&["thermostat.proto"], "out.rs")
//!     .unwrap();
//! ```

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use micropb_gen::{Config, Generator};
use proc_macro2::{Literal, TokenStream};
use prost_reflect::{DescriptorPool, DynamicMessage, FieldDescriptor, Kind, Value};
use quote::{format_ident, quote};

mod limits;

pub type Error = Box<dyn std::error::Error>;

/// Where strings, bytes and lists are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Containers {
    /// Inside the message, with room for the largest value. Every field needs a limit in the contract.
    Heapless,
    /// On the heap. The code must have `extern crate alloc`.
    Alloc,
}

pub struct Builder {
    containers: Containers,
    includes: Vec<PathBuf>,
}

impl Builder {
    pub fn new(containers: Containers) -> Self {
        Builder { containers, includes: Vec::new() }
    }

    /// A directory to search for the files and their imports. `buf/validate/validate.proto`
    /// and `calls/v1alpha1/delivery.proto` are always found.
    pub fn include(mut self, dir: impl Into<PathBuf>) -> Self {
        self.includes.push(dir.into());
        self
    }

    /// Writes the code for these files to `out`. Imported files get no code of their own.
    pub fn compile(mut self, files: &[impl AsRef<Path>], out: impl AsRef<Path>) -> Result<(), Error> {
        self.includes.push(concat!(env!("CARGO_MANIFEST_DIR"), "/include").into());
        let mut c = protox::Compiler::new(&self.includes)?;
        c.include_source_info(true).open_files(files)?;
        for f in c.files().filter_map(|f| f.path()) {
            println!("cargo:rerun-if-changed={}", f.display());
        }
        // Without imports, so that there is no code for them.
        let set = out.as_ref().with_extension("binpb");
        std::fs::write(&set, c.encode_file_descriptor_set())?;
        let pool = c.descriptor_pool();
        let names: BTreeSet<_> = c.files().filter(|f| !f.is_import()).map(|f| f.name().to_owned()).collect();

        let mut g = Generator::new();
        match self.containers {
            Containers::Heapless => g.use_container_heapless(),
            Containers::Alloc => g.use_container_alloc(),
        };
        g.suffixed_package_names(false);
        let mut problems = Vec::new();
        for m in pool.all_messages().filter(|m| names.contains(m.parent_file().name())) {
            for f in m.fields() {
                limits::configure(&mut g, &f, self.containers, &mut problems);
            }
        }
        let methods = calls(&pool, &names, &mut problems);
        if !problems.is_empty() {
            return Err(problems.join("\n").into());
        }
        g.add_service_generator(Calls { methods });
        g.compile_fdset_file(&set, out)?;
        Ok(())
    }
}

struct Call {
    request: &'static str,
    response: &'static str,
    idempotent: bool,
}

struct Calls {
    /// By path, such as `/pkg.Service/Method`.
    methods: HashMap<String, Call>,
}

fn calls(pool: &DescriptorPool, files: &BTreeSet<String>, problems: &mut Vec<String>) -> HashMap<String, Call> {
    let mut all = HashMap::new();
    for s in pool.services().filter(|s| files.contains(s.parent_file().name())) {
        for m in s.methods() {
            let path = format!("/{}/{}", s.full_name(), m.name());
            let options = m.options();
            let mut direction = |stream: bool, option: &str| {
                let value = pool
                    .get_extension_by_name(option)
                    .filter(|e| options.has_extension(e))
                    .and_then(|e| options.get_extension(&e).as_enum_number())
                    .unwrap_or(0);
                match (stream, value) {
                    (false, 0) => "One",
                    (true, 2) => "Live",
                    (true, 0 | 1) => "Reliable",
                    (false, _) => {
                        problems.push(format!("{path}: `{option}` is only for a stream"));
                        "One"
                    }
                    (true, n) => {
                        problems.push(format!("{path}: unknown value {n} of `{option}`"));
                        "Reliable"
                    }
                }
            };
            let request = direction(m.is_client_streaming(), "calls.v1alpha1.request_delivery");
            let response = direction(m.is_server_streaming(), "calls.v1alpha1.response_delivery");
            let idempotent = options.get_field_by_name("idempotency_level").and_then(|v| v.as_enum_number()) == Some(2);
            if idempotent && (request, response) != ("One", "One") {
                problems.push(format!("{path}: only a single call can be idempotent"));
            }
            all.insert(path, Call { request, response, idempotent });
        }
    }
    all
}

impl micropb_gen::ServiceGenerator for Calls {
    fn generate(&mut self, s: &micropb_gen::ServiceView, types: &dyn micropb_gen::TypeResolver) -> TokenStream {
        let full = if s.package.is_empty() { s.name.to_owned() } else { format!("{}.{}", s.package, s.name) };
        let module = format_ident!("{}", snake(s.name));
        let service = format_ident!("{}", s.name);
        let names: Vec<_> = s.methods.iter().map(|m| format_ident!("{}", m.name)).collect();
        let methods = s.methods.iter().zip(&names).map(|(m, ident)| {
            let c = &self.methods[&m.full_path];
            let (name, head) = (m.name, Literal::byte_string(&head(&full, m.name)));
            let (request, response) = (types.rust_path(m.input_type), types.rust_path(m.output_type));
            let (up, down) = (format_ident!("{}", c.request), format_ident!("{}", c.response));
            let idempotent = c.idempotent;
            let doc = format!("`{}`", m.full_path);
            quote! {
                #[doc = #doc]
                #[derive(Clone, Copy, Debug)]
                pub struct #ident;

                impl ::coap_calls::Method for #ident {
                    const SERVICE: &'static str = #full;
                    const NAME: &'static str = #name;
                    const HEAD: &'static [u8] = #head;
                    const REQUEST: ::coap_calls::Direction = ::coap_calls::Direction::#up;
                    const RESPONSE: ::coap_calls::Direction = ::coap_calls::Direction::#down;
                    const IDEMPOTENT: bool = #idempotent;
                    type Request = super::#request;
                    type Response = super::#response;
                }
            }
        });
        let doc = format!("The methods of `{full}`.");
        quote! {
            #[doc = #doc]
            pub mod #module {
                #(#methods)*
            }

            #[derive(Clone, Copy, Debug)]
            pub struct #service;

            impl ::coap_calls::Service for #service {
                const NAME: &'static str = #full;

                fn visit(visitor: &mut impl ::coap_calls::Visitor) {
                    #(visitor.method::<#module::#names>();)*
                }
            }
        }
    }
}

/// The CoAP code POST, then the service and the method as Uri-Path options (RFC 7252, section 3.1).
fn head(service: &str, method: &str) -> Vec<u8> {
    let mut b = vec![0x02];
    for (delta, part) in [(11u8, service), (0, method)] {
        let n = part.len();
        match n {
            0..13 => b.push(delta << 4 | n as u8),
            // CoAP limits a part of a path to 255 bytes, so one more byte is enough up to 268.
            13..=255 => b.extend([delta << 4 | 13, (n - 13) as u8]),
            _ => panic!("{part} is longer than CoAP allows"),
        }
        b.extend(part.as_bytes());
    }
    b
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.char_indices() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}
