//! What happens to an object of the package when it is used twice or a use
//! panics. The rest is tested in Python.

#[path = "../src/exclusive.rs"]
mod exclusive;

use exclusive::{Exclusive, Refusal};

#[test]
fn a_second_use_is_refused_and_a_panic_is_final() {
    let own = Exclusive::new(1);
    let inner = own.with(|value| {
        *value += 1;
        own.with(|_| ())
    });
    assert_eq!(inner, Ok(Err(Refusal::Busy)));
    assert_eq!(own.with(|value| *value), Ok(2));
    assert_eq!(own.with(|_| panic!("a mistake")), Err::<(), _>(Refusal::Panicked));
    assert_eq!(own.with(|value| *value), Err(Refusal::Broken));
}
