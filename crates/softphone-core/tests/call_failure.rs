use softphone_core::{CallFailure, CallFailureClass};

#[test]
fn a_603_with_q850_cause_is_a_declined_call() {
    let failure = CallFailure::parse("603 Decline,Q.850;cause=16");

    assert_eq!(failure.class, CallFailureClass::Declined);
    assert_eq!(failure.code, Some(603));
    assert_eq!(failure.cause, Some(16));
    assert_eq!(failure.text, "603 Decline,Q.850;cause=16");
}

#[test]
fn a_486_is_a_busy_call() {
    let failure = CallFailure::parse("486 Busy Here");

    assert_eq!(failure.class, CallFailureClass::Busy);
    assert_eq!(failure.code, Some(486));
    assert_eq!(failure.cause, None);
}

#[test]
fn a_503_is_unreachable() {
    assert_eq!(
        CallFailure::parse("503 Service Unavailable").class,
        CallFailureClass::Unreachable
    );
}

#[test]
fn a_404_is_not_found() {
    assert_eq!(
        CallFailure::parse("404 Not Found").class,
        CallFailureClass::NotFound
    );
}

#[test]
fn text_without_a_sip_code_is_other() {
    let failure = CallFailure::parse("Call transfered");

    assert_eq!(failure.class, CallFailureClass::Other);
    assert_eq!(failure.code, None);
    assert_eq!(failure.text, "Call transfered");
}

#[test]
fn a_q850_busy_cause_classifies_without_a_sip_code() {
    assert_eq!(
        CallFailure::parse("Session closed,Q.850;cause=17").class,
        CallFailureClass::Busy
    );
}
