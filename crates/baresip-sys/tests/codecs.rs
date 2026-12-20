//! What the running engine reports for audio codecs, and whether that can be
//! set again as a preference.
//!
//! This is an integration test on purpose. baresip clears its codec list on
//! every `baresip_init`, but a statically linked module's `init` runs only the
//! first time it is loaded in a process — so a *second* engine start reports
//! an empty list, and a unit test sharing a process with any other engine test
//! would see exactly that. A test binary of its own gets the first start, which
//! is also the app's shape: one engine per process, never restarted.
//!
//! Which is also why this file holds **one** test. A second `Baresip::start()`
//! in the same binary would report nothing.

use baresip_sys::{AccountConfig, AudioCodec, Baresip, CODEC_MODULES};

#[test]
fn the_build_reports_its_codecs_and_they_can_be_set_back() {
    let phone = Baresip::start().expect("baresip should start");
    let codecs = phone.audio_codecs();

    let names: Vec<&str> = codecs.iter().map(|c| c.name.as_str()).collect();
    println!(
        "audio codecs this build registered: {}",
        codecs
            .iter()
            .map(AudioCodec::id)
            .collect::<Vec<_>>()
            .join(", ")
    );
    assert!(
        names.contains(&"PCMU") && names.contains(&"PCMA"),
        "g711 is always compiled in, so PCMU and PCMA must be reported; got {names:?}"
    );
    for c in &codecs {
        assert!(!c.name.is_empty(), "a codec with no name is not usable");
        assert!(c.srate > 0, "{} must report its sample rate", c.name);
    }

    // Every codec the build compiled in must actually reach the engine.
    //
    // This guards a real failure, not a hypothetical one: the build script
    // decides which codec modules get compiled, and baresip loads only the
    // modules its config names. When the two disagree, the codec is in the
    // archive and absent from the engine with no error anywhere — the card
    // simply never offers it and nothing else notices. The audio backends have
    // the same shape and carry the same warning.
    let reported: Vec<String> = names.iter().map(|n| n.to_ascii_lowercase()).collect();
    let built: Vec<&str> = CODEC_MODULES.split(';').filter(|m| !m.is_empty()).collect();
    assert!(
        !built.is_empty(),
        "this build compiled in no wideband codec; libopus-dev and libspandsp-dev \
         are what enable them"
    );
    for module in built {
        assert!(
            reported.iter().any(|n| n == module),
            "codec module {module:?} was compiled in but never registered; \
             the engine reports {names:?}"
        );
    }

    // Whatever the engine reported has to be acceptable back, or the card
    // could offer a codec it cannot set. Going through `add_account` is the
    // only way from here to the account line, which is private.
    let ids: Vec<String> = codecs.iter().map(AudioCodec::id).collect();
    phone
        .add_account(AccountConfig {
            server: "sip.example.com".into(),
            username: "alice".into(),
            password: "secret".into(),
            codecs: ids.clone(),
            ..Default::default()
        })
        .expect("a preference built from the build's own codecs must be accepted");

    // And an account with no preference must be equally fine — the engine's
    // own order is the default, not an error.
    phone
        .add_account(AccountConfig {
            server: "sip.example.com".into(),
            username: "alice".into(),
            password: "secret".into(),
            ..Default::default()
        })
        .expect("an account with no codec preference must be accepted");
}
