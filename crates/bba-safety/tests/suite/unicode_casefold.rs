use bba_safety::unicode_casefold;

#[test]
fn unicode_casefold_handles_full_multichar_and_cross_script_equivalences() {
    // German sharp-s (both lowercase ß and capital ẞ) folds to "ss".
    assert_eq!(unicode_casefold("Straße"), "strasse");
    assert_eq!(unicode_casefold("STRASSE"), "strasse");
    assert_eq!(unicode_casefold("STRAẞE"), "strasse");
    assert_eq!(unicode_casefold("Straße"), unicode_casefold("STRASSE"));

    // Greek final sigma (ς) and uppercase sigma (Σ) fold identically to σ.
    assert_eq!(unicode_casefold("ΟΔΥΣΣΕΥΣ"), unicode_casefold("οδυσσευς"));
    assert_eq!(unicode_casefold("οδυσσευς"), unicode_casefold("οδυσσευσ"));

    // Accented Latin, Cyrillic, and compatibility ligatures fold deterministically.
    assert_eq!(unicode_casefold("Café"), unicode_casefold("CAFÉ"));
    assert_eq!(unicode_casefold("Киев"), unicode_casefold("КИЕВ"));
    assert_eq!(unicode_casefold("ﬁle"), unicode_casefold("FILE"));

    // Cherokee lowercase and uppercase blocks fold onto the same canonical block.
    assert_eq!(
        unicode_casefold("\u{13A0}\u{13F0}"),
        unicode_casefold("\u{AB70}\u{13F8}")
    );

    // Default_Ignorable_Code_Point values (including Mongolian free variation selectors U+180B)
    // are deleted per UAX #15 toNFKC_Casefold.
    assert_eq!(
        unicode_casefold("foo\u{180B}bar"),
        unicode_casefold("FOOBAR")
    );
    assert_eq!(
        unicode_casefold("soft\u{00AD}hyphen\u{200B}test"),
        "softhyphentest"
    );
}
