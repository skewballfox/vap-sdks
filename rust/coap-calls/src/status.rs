/// The status codes of gRPC (rule X6). An unknown number becomes `Unknown`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Code {
    Ok = 0,
    Cancelled = 1,
    Unknown = 2,
    InvalidArgument = 3,
    DeadlineExceeded = 4,
    NotFound = 5,
    AlreadyExists = 6,
    PermissionDenied = 7,
    ResourceExhausted = 8,
    FailedPrecondition = 9,
    Aborted = 10,
    OutOfRange = 11,
    Unimplemented = 12,
    Internal = 13,
    Unavailable = 14,
    DataLoss = 15,
    Unauthenticated = 16,
}

impl Code {
    pub const ALL: [Code; 17] = [
        Code::Ok,
        Code::Cancelled,
        Code::Unknown,
        Code::InvalidArgument,
        Code::DeadlineExceeded,
        Code::NotFound,
        Code::AlreadyExists,
        Code::PermissionDenied,
        Code::ResourceExhausted,
        Code::FailedPrecondition,
        Code::Aborted,
        Code::OutOfRange,
        Code::Unimplemented,
        Code::Internal,
        Code::Unavailable,
        Code::DataLoss,
        Code::Unauthenticated,
    ];

    /// The CoAP response code of a failed single call (rule X18).
    pub const fn coap(self) -> u8 {
        match self {
            Code::Unimplemented => 0xa1,    // 5.01
            Code::InvalidArgument => 0x80,  // 4.00
            Code::Unauthenticated => 0x81,  // 4.01
            Code::PermissionDenied => 0x83, // 4.03
            Code::NotFound => 0x84,         // 4.04
            _ => 0xa0,                      // 5.00
        }
    }
}

impl From<u64> for Code {
    fn from(n: u64) -> Self {
        usize::try_from(n).ok().and_then(|n| Code::ALL.get(n).copied()).unwrap_or(Code::Unknown)
    }
}

/// How a call ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status<'a> {
    pub code: Code,
    /// For logs. When written, it is cut to [`Status::MAX_TEXT`] bytes.
    pub text: &'a str,
}

impl<'a> Status<'a> {
    pub const OK: Status<'static> = Status { code: Code::Ok, text: "" };

    /// The longest text that may be sent (rule X6).
    pub const MAX_TEXT: usize = 128;

    pub(crate) fn write(&self, w: &mut crate::Writer) -> Result<(), crate::TooSmall> {
        w.varint(self.code as u64)?;
        w.bytes(&self.text.as_bytes()[..self.text.floor_char_boundary(Self::MAX_TEXT)])
    }

    /// `None` if the bytes are not a status.
    pub fn decode(mut b: &'a [u8]) -> Option<Self> {
        let code = crate::packet::take_varint(&mut b)?.into();
        Some(Status { code, text: core::str::from_utf8(b).ok()? })
    }
}
