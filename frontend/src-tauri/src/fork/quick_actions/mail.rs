//! FORK: F11 - email for quick actions: which addresses are mine (one rule
//! for the prompt's attendee list and for "Open in Mail"), and the check on
//! the `mailto:` draft the meeting page hands over. The command opens only
//! what `forkBuildMailto` (`frontend/src/lib/forkQuickActions.ts`) builds:
//! recipients, a subject and a body, every part percent-encoded. Keep the two
//! in step; the tests below use URLs the frontend tests produce.

use sqlx::SqlitePool;
use tauri::{AppHandle, Runtime};

/// My addresses: every connected calendar account, plus the account the
/// meeting's calendar event came from. Trimmed and lowercased.
pub fn my_emails(accounts: &[String], event_account: Option<&str>) -> Vec<String> {
    let mut mine: Vec<String> = Vec::new();
    for email in accounts.iter().map(String::as_str).chain(event_account) {
        let email = email.trim().to_lowercase();
        if !email.is_empty() && !mine.contains(&email) {
            mine.push(email);
        }
    }
    mine
}

/// True if `email` is one of [`my_emails`], ignoring case and spaces.
pub fn is_mine(email: &str, mine: &[String]) -> bool {
    let email = email.trim().to_lowercase();
    mine.contains(&email)
}

/// [`my_emails`] for a meeting. The accounts come from the calendar settings
/// file, never the Keychain.
pub async fn my_emails_for_meeting<R: Runtime>(
    app: &AppHandle<R>,
    pool: &SqlitePool,
    meeting_id: &str,
) -> Vec<String> {
    let accounts: Vec<String> = crate::fork::calendar::service::accounts(app)
        .into_iter()
        .map(|a| a.email)
        .collect();
    let event_account = match crate::fork::calendar::store::get(pool, meeting_id).await {
        Ok(row) => row.and_then(|r| r.event).map(|e| e.account),
        Err(e) => {
            log::warn!(
                "Could not read the calendar event of meeting {}: {}",
                meeting_id,
                e
            );
            None
        }
    };
    my_emails(&accounts, event_account.as_deref())
}

/// Longest draft URL opened. The page keeps its drafts to 8,000 characters.
pub const MAX_URL_CHARS: usize = 10_000;

pub const NOT_A_DRAFT: &str = "Only an email draft can be opened here.";
pub const TOO_LONG: &str =
    "This email is too long to open as a draft. Copy it and paste it into a new email instead.";
pub const BAD_ADDRESS: &str =
    "The email draft has an address that does not look like an email address.";
pub const BAD_FIELDS: &str = "An email draft can only have recipients, a subject and a body.";
pub const BAD_SUBJECT: &str =
    "The email subject cannot contain line breaks or other control characters.";
pub const BAD_ENCODING: &str = "The email draft is not encoded correctly.";

/// Checks a draft before it is opened. Refusals are plain sentences.
pub fn check_draft(url: &str) -> Result<(), &'static str> {
    if url.len() > MAX_URL_CHARS {
        return Err(TOO_LONG);
    }
    if !url.is_ascii() {
        return Err(BAD_ENCODING);
    }
    let rest = match url.get(..7) {
        Some(scheme) if scheme.eq_ignore_ascii_case("mailto:") => &url[7..],
        _ => return Err(NOT_A_DRAFT),
    };
    let (to, query) = match rest.split_once('?') {
        Some((to, query)) => (to, Some(query)),
        None => (rest, None),
    };
    if !to.is_empty() {
        for address in to.split(',') {
            if !plausible_email(&decode(address)?) {
                return Err(BAD_ADDRESS);
            }
        }
    }
    let Some(query) = query else {
        return Ok(());
    };
    let (mut subject, mut body) = (false, false);
    for field in query.split('&') {
        let (name, value) = field.split_once('=').ok_or(BAD_FIELDS)?;
        if name.eq_ignore_ascii_case("subject") && !subject {
            subject = true;
            if decode(value)?.chars().any(char::is_control) {
                return Err(BAD_SUBJECT);
            }
        } else if name.eq_ignore_ascii_case("body") && !body {
            body = true;
            if decode(value)?
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
            {
                return Err(BAD_ENCODING);
            }
        } else {
            return Err(BAD_FIELDS);
        }
    }
    Ok(())
}

/// Characters `encodeURIComponent` leaves as they are.
fn left_as_is(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte)
}

/// Decodes one percent-encoded part. Anything `encodeURIComponent` would not
/// have produced, or bytes that are not UTF-8, is refused.
fn decode(part: &str) -> Result<String, &'static str> {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = part.get(i + 1..i + 3).ok_or(BAD_ENCODING)?;
                if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(BAD_ENCODING);
                }
                out.push(u8::from_str_radix(hex, 16).map_err(|_| BAD_ENCODING)?);
                i += 3;
            }
            byte if left_as_is(byte) => {
                out.push(byte);
                i += 1;
            }
            _ => return Err(BAD_ENCODING),
        }
    }
    String::from_utf8(out).map_err(|_| BAD_ENCODING)
}

/// One address that looks like an email address: one `@` with something on
/// each side, no spaces, control characters or characters that separate or
/// quote addresses, and a domain of ASCII letters, digits, hyphens and dots.
/// The same rule as `forkPlausibleEmail` in the frontend.
pub fn plausible_email(address: &str) -> bool {
    let Some((local, domain)) = address.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !address
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || ",;:<>()[]\\\"".contains(c))
        && domain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    /// URLs `forkBuildMailto` produces, copied from
    /// `frontend/tests/lib/fork-quick-actions.test.ts` ("drafts the mail
    /// command accepts"). If the frontend changes how it builds a draft, both
    /// tests must change together.
    const FROM_THE_FRONTEND: [&str; 4] = [
        "mailto:ed%40example.com,sam%2Bnews%40example.com?subject=Q%26A%3F%20Caf%C3%A9%20%E2%80%93%2050%25%20done&body=Line%20one%20%26%20two%3F%0D%0ALine%202%20%3D%20%C3%BCber%0D%0A%0D%0ABye%20%231",
        "mailto:?subject=Hi&body=Text",
        "mailto:o'brien%40example.co.uk?subject=Follow-up%3A%20Pricing%20(Q4)%20review&body=Tab%09here%0D%0A*%20not%20a%20list%20~%20!%20%F0%9F%8E%89",
        "mailto:?subject=Hi&body=",
    ];

    #[test]
    fn drafts_built_by_the_meeting_page_are_accepted() {
        for url in FROM_THE_FRONTEND {
            assert_eq!(check_draft(url), Ok(()), "{}", url);
        }
        // The longest draft the page builds: a body cut to fit 8,000 characters.
        let cut = format!("mailto:?subject=Hi&body={}%E2%80%A6", "%C3%A9".repeat(1327));
        assert_eq!(cut.len(), 7995);
        assert_eq!(check_draft(&cut), Ok(()));
        // Fields in any order, names in any case, recipients only.
        assert_eq!(check_draft("MAILTO:?body=b&SUBJECT=s"), Ok(()));
        assert_eq!(check_draft("mailto:ed%40example.com"), Ok(()));
        assert_eq!(check_draft("mailto:"), Ok(()));
    }

    #[test]
    fn only_mailto_urls_are_opened() {
        for url in [
            "https://example.com",
            "file:///etc/passwd",
            "mail",
            "",
            " mailto:?subject=Hi",
            "\tmailto:?subject=Hi",
            "x-mailto:?subject=Hi",
            "mailto?subject=Hi",
        ] {
            assert_eq!(check_draft(url), Err(NOT_A_DRAFT), "{:?}", url);
        }
    }

    #[test]
    fn only_ascii_is_accepted() {
        for url in [
            "mailto:?subject=Café",
            "mailto:ed@exämple.com",
            "mailto:?body=\u{2028}",
        ] {
            assert_eq!(check_draft(url), Err(BAD_ENCODING), "{:?}", url);
        }
    }

    #[test]
    fn only_a_subject_and_a_body_are_allowed_once_each() {
        for url in [
            "mailto:?attach=%2Fetc%2Fpasswd",
            "mailto:x%40y.z?attachment=%2FUsers%2Fme%2Ffile",
            "mailto:?subject=Hi&cc=eve%40example.com",
            "mailto:?subject=Hi&bcc=eve%40example.com",
            "mailto:?to=eve%40example.com",
            "mailto:?from=eve%40example.com",
            "mailto:?in-reply-to=x",
            "mailto:?X-Anything=1",
            "mailto:?subject=Hi&subject=Again",
            "mailto:?body=a&body=b",
            "mailto:?BODY=a&body=b",
            "mailto:?subject",
            "mailto:?",
            "mailto:?subject=Hi&",
            "mailto:?&subject=Hi",
            "mailto:?%73ubject=Hi",
        ] {
            assert_eq!(check_draft(url), Err(BAD_FIELDS), "{:?}", url);
        }
    }

    #[test]
    fn the_subject_cannot_hold_a_line_break() {
        for url in [
            "mailto:?subject=Hi%0D%0ABcc%3A%20eve%40example.com",
            "mailto:?subject=Hi%0Athere",
            "mailto:?subject=Hi%0Dthere",
            "mailto:?subject=Hi%09there",
            "mailto:?subject=Hi%00",
        ] {
            assert_eq!(check_draft(url), Err(BAD_SUBJECT), "{:?}", url);
        }
        // The body can.
        assert_eq!(
            check_draft("mailto:?body=Line%0D%0Atwo%0Athree%09tab"),
            Ok(())
        );
        assert_eq!(check_draft("mailto:?body=nul%00"), Err(BAD_ENCODING));
    }

    #[test]
    fn raw_or_broken_encoding_is_refused() {
        for url in [
            "mailto:ed@example.com",
            "mailto:?subject=two words",
            "mailto:?body=raw line\nbreak",
            "mailto:?subject=a+b",
            "mailto:?subject=a=b",
            "mailto:?subject=a%2",
            "mailto:?subject=a%zz",
            "mailto:?subject=%C3",
            "mailto:?subject=Hi#fragment",
            "mailto:?subject=a?b",
        ] {
            assert_eq!(check_draft(url), Err(BAD_ENCODING), "{:?}", url);
        }
    }

    #[test]
    fn every_recipient_must_look_like_an_email_address() {
        for url in [
            "mailto:not-an-address",
            "mailto:%40example.com",
            "mailto:ed%40",
            "mailto:ed%40a%40b.com",
            "mailto:ed%40example.com,",
            "mailto:,ed%40example.com",
            "mailto:ed%40example.com,,sam%40example.com",
            "mailto:ed%40example.com%0D%0ABcc%3A%20eve%40example.com",
            "mailto:ed%20smith%40example.com",
            "mailto:ed%40example.com%2Ceve%40example.com",
            "mailto:%3Ceve%40example.com%3E",
            "mailto:ed%40.example.com",
            "mailto:ed%40example.com.",
            "mailto:ed%40ex_ample.com",
        ] {
            assert_eq!(check_draft(url), Err(BAD_ADDRESS), "{:?}", url);
        }
    }

    #[test]
    fn a_draft_over_the_limit_says_it_is_too_long() {
        let url = format!("mailto:?body={}", "a".repeat(MAX_URL_CHARS));
        assert_eq!(check_draft(&url), Err(TOO_LONG));
        let to = vec!["ed%40example.com"; 700].join(",");
        assert_eq!(
            check_draft(&format!("mailto:{}?subject=Hi", to)),
            Err(TOO_LONG)
        );
    }

    #[test]
    fn my_addresses_are_my_accounts_and_the_event_s_account() {
        let accounts = vec![
            " Stuart@Example.com ".to_string(),
            "stuart@example.com".to_string(),
        ];
        let mine = my_emails(&accounts, Some("Work@Corp.example"));
        assert_eq!(mine, vec!["stuart@example.com", "work@corp.example"]);
        assert!(is_mine("STUART@example.com", &mine));
        assert!(is_mine(" work@corp.example", &mine));
        assert!(!is_mine("ed@example.com", &mine));
        assert_eq!(my_emails(&[], None), Vec::<String>::new());
        assert_eq!(my_emails(&[], Some(" ")), Vec::<String>::new());
    }

    #[test]
    fn plausible_addresses() {
        for ok in [
            "ed@example.com",
            "sam+news@example.com",
            "o'brien@example.co.uk",
            "x@localhost",
            "jöns@example.se",
            "room-1@resource.calendar.google.com",
        ] {
            assert!(plausible_email(ok), "{}", ok);
        }
        for bad in [
            "",
            "ed",
            "@example.com",
            "ed@",
            "a@b@c.com",
            "ed smith@example.com",
            "ed@exa mple.com",
            "ed@example.com\r\n",
            "a,b@example.com",
            "\"ed\"@example.com",
            "<ed@example.com>",
            "ed@exämple.com",
            "ed@.example.com",
        ] {
            assert!(!plausible_email(bad), "{:?}", bad);
        }
    }
}
