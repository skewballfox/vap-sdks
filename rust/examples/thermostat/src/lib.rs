//! CoAP calls for a contract that has nothing to do with VAP. See `thermostat.proto`.
#![no_std]

#[allow(clippy::all, non_camel_case_types, non_snake_case, unused)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/thermostat.rs"));
}

pub use generated::home::v1::*;

#[cfg(test)]
mod tests {
    use super::*;
    use coap_calls::{Direction, Method, message};
    use thermostat_service::{SetTarget, UploadSchedule, Watch};

    #[test]
    fn a_call_becomes_a_coap_message() {
        let mut m = SetTargetRequest { tenths: 215, ..Default::default() };
        m.room.push_str("hall").unwrap();
        let mut b = [0; 100];
        let n = message::request::<SetTarget>(&m, &mut b).unwrap();
        // POST, then Uri-Path "home.v1.ThermostatService" (25 bytes) and "SetTarget".
        assert_eq!(b[..n], *b"\x02\xbd\x0chome.v1.ThermostatService\x09SetTarget\xff\x08\xae\x03\x12\x04hall");
    }

    #[test]
    fn each_method_knows_how_it_delivers() {
        assert_eq!((SetTarget::REQUEST, SetTarget::RESPONSE), (Direction::One, Direction::One));
        assert_eq!((Watch::REQUEST, Watch::RESPONSE), (Direction::One, Direction::Live));
        assert_eq!((UploadSchedule::REQUEST, UploadSchedule::RESPONSE), (Direction::Reliable, Direction::One));
        assert_eq!([SetTarget::STREAMING, Watch::STREAMING, UploadSchedule::STREAMING], [false, true, true]);
        assert_eq!([SetTarget::IDEMPOTENT, Watch::IDEMPOTENT], [true, false]);
    }

    #[test]
    fn sizes_come_from_the_contract() {
        let mut m = WatchRequest::default();
        for _ in 0..4 {
            m.rooms.push("0123456789abcdef".try_into().unwrap()).unwrap();
        }
        assert!(m.rooms.push(Default::default()).is_err());
        assert!(m.rooms[0].push('x').is_err());
    }
}
