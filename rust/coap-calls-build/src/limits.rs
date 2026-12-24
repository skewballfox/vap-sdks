//! Reads the Protovalidate limits of a field, and gives them to micropb.

use super::*;

pub fn configure(g: &mut Generator, f: &FieldDescriptor, containers: Containers, problems: &mut Vec<String>) {
    if containers == Containers::Alloc {
        return;
    }
    let path = format!(".{}", f.full_name());
    if f.is_map() {
        problems.push(format!("{path}: maps are not supported without a heap"));
        return;
    }
    let rules = rules(f);
    let mut config = Config::new();
    let mut limit = |rules: Option<&DynamicMessage>, config: Config| match f.kind() {
        Kind::String | Kind::Bytes => match size(rules, f) {
            Some(n) => config.max_bytes(n),
            None => {
                problems.push(format!("{path}: needs a largest size in bytes"));
                config
            }
        },
        _ => config,
    };
    if f.is_list() {
        let list = rules.as_ref().and_then(|r| message(r, "repeated"));
        let items = list.as_ref().and_then(|r| message(r, "items"));
        let elements = limit(items.as_ref(), Config::new());
        g.configure(&format!("{path}.elem"), elements);
        match list.as_ref().and_then(|r| number(r, "max_items")) {
            Some(n) => config = config.max_len(n),
            None => problems.push(format!("{path}: needs `max_items`")),
        }
    } else {
        config = limit(rules.as_ref(), config);
    }
    g.configure(&path, config);
}

fn rules(f: &FieldDescriptor) -> Option<DynamicMessage> {
    let e = f.parent_pool().get_extension_by_name("buf.validate.field")?;
    let options = f.options();
    options.has_extension(&e).then(|| options.get_extension(&e).as_message().cloned())?
}

/// The most bytes that a string or bytes field can have. Limits in characters do not count.
fn size(rules: Option<&DynamicMessage>, f: &FieldDescriptor) -> Option<u32> {
    let rules = rules?;
    if f.kind() == Kind::String {
        let r = message(rules, "string")?;
        number(&r, "max_bytes").or_else(|| number(&r, "len_bytes"))
    } else {
        let r = message(rules, "bytes")?;
        number(&r, "max_len").or_else(|| number(&r, "len"))
    }
}

fn message(m: &DynamicMessage, field: &str) -> Option<DynamicMessage> {
    m.has_field_by_name(field).then(|| m.get_field_by_name(field)?.as_message().cloned())?
}

fn number(m: &DynamicMessage, field: &str) -> Option<u32> {
    match m.has_field_by_name(field).then(|| m.get_field_by_name(field))??.as_ref() {
        Value::U64(n) => u32::try_from(*n).ok(),
        _ => None,
    }
}
