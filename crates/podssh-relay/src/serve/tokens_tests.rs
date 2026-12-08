use super::*;

#[test]
fn a_minted_token_is_taken_until_its_end_and_by_its_relay_alone() {
    let tokens = Tokens::new([1; 32]);
    let (token, expiry) = tokens.mint(1_000, 60_000);
    assert_eq!(expiry, 61_000);
    assert!(token.starts_with("ephm1.61000.forward."), "{token}");
    assert!(tokens.check(&token, 60_999));
    assert!(!tokens.check(&token, 61_000), "ended");
    assert!(!Tokens::new([2; 32]).check(&token, 1_000), "another relay's secret");
}

#[test]
fn a_changed_or_malformed_token_is_refused() {
    let tokens = Tokens::new([1; 32]);
    let (token, _) = tokens.mint(1_000, 60_000);
    let later = token.replacen("ephm1.61000", "ephm1.99000", 1);
    assert!(!tokens.check(&later, 1_000), "a later expiry under the old MAC");
    for bad in ["", "ephm1", "ephm1.x.forward.y", "ephm1.61000.reverse.AAAA", &format!("{token}.extra")] {
        assert!(!tokens.check(bad, 1_000), "{bad:?}");
    }
    let (long, _) = tokens.mint(1_000, u64::MAX / 2);
    assert!(tokens.check(&long, 1_000), "the lifetime is cut to 72 h, not refused");
}

#[test]
fn a_challenge_is_this_relays_until_its_end_and_no_token() {
    let tokens = Tokens::new([1; 32]);
    let (challenge, ends) = tokens.challenge(1_000, 60_000).unwrap();
    assert_eq!(ends, 61_000);
    assert_eq!(tokens.check_challenge(&challenge, 60_999), Some(61_000));
    assert_eq!(tokens.check_challenge(&challenge, 61_000), None, "ended");
    assert_eq!(Tokens::new([2; 32]).check_challenge(&challenge, 1_000), None, "another relay's");
    assert!(!tokens.check(&challenge, 1_000), "a challenge is no token");
    let (token, _) = tokens.mint(1_000, 60_000);
    assert_eq!(tokens.check_challenge(&token, 1_000), None, "a token is no challenge");
    let later = challenge.replacen("c1.61000", "c1.99000", 1);
    assert_eq!(tokens.check_challenge(&later, 1_000), None, "a later end under the old MAC");
    assert_ne!(tokens.challenge(1_000, 60_000).unwrap().0, challenge, "each is drawn");
}

/// T-326: a token of one session is taken once, also by a second use
/// at once; until its end alone, by its relay alone; it is no token of
/// the contract's form, nor a challenge; and a token of 72 h is taken at
/// each upgrade, as before.
#[test]
fn a_token_of_one_session_is_taken_once_and_no_other_is_one() {
    let tokens = Tokens::new([1; 32]);
    let (once, expiry) = tokens.mint_once(1_000).unwrap();
    assert_eq!(expiry, 1_000 + ONCE_LIFETIME_MS);
    assert!(once.starts_with(&format!("once1.{expiry}.")), "{once}");
    assert!(tokens.is_once(&once, 2_000) && !tokens.check(&once, 2_000), "no token of the contract's form");
    assert_eq!(tokens.check_challenge(&once, 2_000), None, "no challenge");
    assert!(!Tokens::new([2; 32]).is_once(&once, 2_000), "another relay's secret");
    assert!(!tokens.is_once(&once, expiry), "ended");
    assert!(tokens.take(&once, 2_000), "the first upgrade");
    assert!(!tokens.take(&once, 2_001) && !tokens.is_once(&once, 2_001), "a second use");
    assert_ne!(tokens.mint_once(1_000).unwrap().0, once, "each is drawn");
    let later = once.replacen(&format!("once1.{expiry}"), &format!("once1.{}", expiry + 1), 1);
    assert!(!tokens.is_once(&later, 2_000), "a later end under the old MAC");
    let (forward, _) = tokens.mint(1_000, 60_000);
    assert!(!tokens.is_once(&forward, 2_000), "a token of 72 h is no token of one session");
    assert!(tokens.take(&forward, 2_000) && tokens.take(&forward, 2_001), "taken at each upgrade");
}

/// The spent tokens of one session are kept until their end, then
/// forgotten; past [`SPENT_MAX`] one more is refused, not taken twice.
#[test]
fn the_spent_tokens_are_kept_until_their_end_and_bounded() {
    let tokens = Tokens::new([1; 32]);
    let (first, expiry) = tokens.mint_once(1_000).unwrap();
    assert!(tokens.take(&first, 1_001));
    let (second, _) = tokens.mint_once(expiry).unwrap();
    assert!(tokens.take(&second, expiry + 1), "the first is forgotten at its end");
    assert_eq!(tokens.spent.lock().unwrap().len(), 1);
    let full: HashMap<String, u64> = (0..SPENT_MAX).map(|i| (format!("n{i}"), u64::MAX)).collect();
    *tokens.spent.lock().unwrap() = full;
    let (third, _) = tokens.mint_once(expiry).unwrap();
    assert!(!tokens.take(&third, expiry + 2), "refused when the record of spent tokens is full");
}

/// T-1133: the shared vectors of each deployment and middleware
/// (`relay-token-vectors.json` of the operator's setup): a token made under
/// a deployment's `MINT_SECRET` is this role's token of the same scope, byte
/// for byte, and the MAC alone is checked here (each vector has ended).
const VECTORS: [(&str, u64, Scope, &str); 4] = [
    (
        "test-mint-secret-0123456789abcdef",
        1_767_225_600_000,
        Scope::Forward,
        "1975cc64d7ab91d4190b25869c0b8b8ffe59e737f1303b24803a427635fcdad5",
    ),
    (
        "test-mint-secret-0123456789abcdef",
        1_767_225_600_000,
        Scope::Iroh,
        "ae328c25728feca2fe734b368429e8ff1addb8deafb9d97722503aa288e403aa",
    ),
    (
        "päßwörd ünïcode ✓",
        1_800_000_000_123,
        Scope::Forward,
        "cc3eeac3fbe19bbb0cbe3601d25bbeba8774a14e2a61815080f1722543e54937",
    ),
    ("x", 1, Scope::Iroh, "9a194f04ee0d73932395738e20f3e41f616c94ee2028d36e3b4de0b8bc3a8102"),
];

#[test]
fn a_token_of_the_shared_vectors_is_made_and_taken_as_the_worker_makes_it() {
    for (secret, expiry, scope, mac) in VECTORS {
        let tokens = Tokens::new([7; 32]).with_secret(scope, secret.as_bytes().to_vec());
        let want = format!("ephm1.{expiry}.{}.{mac}", scope.word());
        // Minted a millisecond before its end, the token is the vector's.
        assert_eq!(tokens.mint_scope(scope, expiry - 1, 1), (want.clone(), expiry), "{secret}");
        assert!(tokens.check_scope(&want, scope, expiry - 1), "{want}");
        let upper = format!("ephm1.{expiry}.{}.{}", scope.word(), mac.to_ascii_uppercase());
        assert!(tokens.check_scope(&upper, scope, expiry - 1), "upper-case hex");
        assert!(!tokens.check_scope(&want, scope, expiry), "ended");
        let other = if scope == Scope::Forward { Scope::Iroh } else { Scope::Forward };
        assert!(!tokens.check_scope(&want, other, expiry - 1), "another scope");
        assert!(!Tokens::new([7; 32]).check_scope(&want, scope, expiry - 1), "this run's secret, not the owner's");
    }
}

/// A token ends 72 h after it is checked at most, with a few minutes for a
/// clock of another host; a scope with no owner's secret takes this run's.
#[test]
fn a_token_of_another_host_may_end_a_few_minutes_past_72_hours() {
    let tokens = Tokens::new([1; 32]).with_secret(Scope::Forward, b"s".to_vec());
    let now = 10_000_000;
    let (token, _) = tokens.mint(now + SKEW_MS, LIFETIME_MS);
    assert!(tokens.check(&token, now), "minted by a clock {SKEW_MS} ms ahead");
    let (later, _) = tokens.mint(now + SKEW_MS + 1, LIFETIME_MS);
    assert!(!tokens.check(&later, now), "past the skew");
    for bad in [
        format!("ephm1.+{}.forward.00", now + 1),
        format!("ephm1.{}.forward.0g", now + 1),
        format!("ephm1.{}.forward.", now + 1),
    ] {
        assert!(!tokens.check(&bad, now), "{bad}");
    }
    assert!(tokens.owns(Scope::Forward) && !tokens.owns(Scope::Iroh));
    let (iroh, _) = tokens.mint_scope(Scope::Iroh, now, 1_000);
    assert!(tokens.check_scope(&iroh, Scope::Iroh, now) && !Tokens::new([2; 32]).check_scope(&iroh, Scope::Iroh, now));
}

/// The scope of a mint follows the name asked for: `iroh` for a name with
/// that label where the role mints it, else `forward`.
#[test]
fn a_mint_at_a_name_of_the_iroh_relay_mints_iroh_where_the_role_does() {
    let table = [
        (Some("mw-lax-1.iroh.relay.ajam.dev"), true, Scope::Iroh),
        (Some("MW-LAX-1.IROH.relay.ajam.dev:443"), true, Scope::Iroh),
        (Some("mw-lax-1.iroh.relay.ajam.dev"), false, Scope::Forward),
        (Some("mw-lax-1.ssh.relay.ajam.dev"), true, Scope::Forward),
        (Some("irohx.example"), true, Scope::Forward),
        (Some("[::1]:443"), true, Scope::Forward),
        (None, true, Scope::Forward),
    ];
    for (host, iroh, want) in table {
        assert_eq!(Scope::of_host(host, iroh), want, "{host:?} {iroh}");
    }
    assert_eq!(Scope::of("iroh"), Some(Scope::Iroh));
    assert_eq!(Scope::of("Forward"), None);
}
