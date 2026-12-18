//! Off-platform signals in decrypted Marketplace messages: listing relays and quotes on a request
//! for quotes.
//!
//! The commonest Marketplace scam moves the deal off hg ("message me on Telegram", "pay me by
//! gift card", "send the USDC to 0x…"), where there is no receipt, no deal rating and no flag.
//! These messages are end-to-end encrypted, so only the reader's `hgy` can look. [`scan_off_platform`]
//! is a pure, deterministic and local scan: it never blocks, hides or changes a message, and
//! sends nothing anywhere. `hgy` shows its signals beside the message.
//!
//! The rules are the row 28 design's table R1–R5 (normalization N1–N6, cue lists, a byte window
//! per signal, negation NEG1/NEG2). Each rule says which normalized copy it reads:
//! - `cased`: NFKC, deceptive controls removed, Cyrillic and Greek lookalikes and alternate line
//!   breaks (`\r`, `U+2028`, `U+2029`) folded, case kept;
//! - `plain`: `cased` lowercased;
//! - `words`: `plain` with digits inside letter tokens folded (`g1ft` → `gift`), spaced-out
//!   letters joined (`w h a t s a p p`) and spelled-out links folded (`t[.]me`, `wa dot me`).

mod normalize;
mod payment;
mod rules;
mod text;

/// One kind of request to continue a Marketplace deal off hg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OffPlatformSignal {
    /// An outside chat app: an invite link, or an app name beside a contact cue or a label.
    MessagingApp,
    /// An email address beside a contact cue (an address alone, such as a signature, never counts).
    EmailAddress,
    /// A phone number beside a call, text or chat-app cue (a number alone never counts).
    PhoneNumber,
    /// A payment outside hg: a named method asked for, a payment link, an IBAN, or a wallet
    /// address beside a payment cue.
    OutsidePayment,
    /// An explicit request to leave hg ("pay outside hg", "take this off hg").
    OffHg,
}

impl OffPlatformSignal {
    /// Every signal, in wire order.
    pub const ALL: [Self; 5] = [
        Self::MessagingApp,
        Self::EmailAddress,
        Self::PhoneNumber,
        Self::OutsidePayment,
        Self::OffHg,
    ];

    /// The stable wire name used in `hgy`'s JSON (`off_platform`).
    #[must_use]
    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::MessagingApp => "messaging_app",
            Self::EmailAddress => "email_address",
            Self::PhoneNumber => "phone_number",
            Self::OutsidePayment => "outside_payment",
            Self::OffHg => "off_hg",
        }
    }

    /// The words `hgy` prints for the signal in its warning line.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MessagingApp => "messaging app",
            Self::EmailAddress => "email address",
            Self::PhoneNumber => "phone number",
            Self::OutsidePayment => "outside payment",
            Self::OffHg => "leaving hg",
        }
    }
}

/// Scan one decrypted message body for requests to continue off hg.
///
/// Returns each signal at most once, in [`OffPlatformSignal::ALL`] order; empty when the message
/// asks nothing of the kind. Linear in the body's length.
#[must_use]
pub fn scan_off_platform(body: &str) -> Vec<OffPlatformSignal> {
    let cased = normalize::cased(body);
    let plain = cased.to_lowercase();
    let words = normalize::words(&plain);
    let cased_text = text::Text::new(&cased);
    let plain_text = text::Text::new(&plain);
    let words_text = text::Text::new(&words);

    let mut out = Vec::new();
    if rules::messaging_app(&words_text) {
        out.push(OffPlatformSignal::MessagingApp);
    }
    if rules::email_address(&plain_text) {
        out.push(OffPlatformSignal::EmailAddress);
    }
    if rules::phone_number(&plain_text) {
        out.push(OffPlatformSignal::PhoneNumber);
    }
    if payment::outside_payment(&words_text, &cased_text) {
        out.push(OffPlatformSignal::OutsidePayment);
    }
    if rules::off_hg(&plain_text) {
        out.push(OffPlatformSignal::OffHg);
    }
    out
}
