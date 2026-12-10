//! Outlook replies keep only the new text, whatever the language Outlook
//! wrote the reply header in (plain text and HTML).

use langmail::{preprocess, preprocess_parsed, ParsedInput, PreprocessOptions};

static DE_EML: &[u8] = include_bytes!("../../../fixtures/outlook-reply-de.eml");
static FR_EML: &[u8] = include_bytes!("../../../fixtures/outlook-reply-fr.eml");
static ES_EML: &[u8] = include_bytes!("../../../fixtures/outlook-reply-es.eml");
static EN_EML: &[u8] = include_bytes!("../../../fixtures/outlook-reply-en.eml");
static MAC_EN_EML: &[u8] = include_bytes!("../../../fixtures/outlook-mac-reply-en.eml");

fn assert_reply_only(body: &str, new_text: &str, quoted_text: &str) {
    assert!(body.contains(new_text), "new text missing, body:\n{body}");
    assert!(
        !body.contains(quoted_text),
        "quoted text left in, body:\n{body}"
    );
    for leftover in ["* * *", "---", "___"] {
        assert!(
            !body.trim_end().ends_with(leftover),
            "separator left at the end, body:\n{body}"
        );
    }
}

#[test]
fn test_german_plain_text() {
    let out = preprocess(DE_EML).unwrap();
    assert_reply_only(
        &out.body,
        "Bitte die Lieferung nach Berlin schicken, nicht nach München.",
        "Bitte schicken Sie",
    );
}

#[test]
fn test_german_html() {
    let html = r#"<html><body><div class="WordSection1"><p class="MsoNormal">Bitte die Lieferung nach Berlin schicken, nicht nach München.<o:p></o:p></p><p class="MsoNormal"><o:p>&nbsp;</o:p></p><div><div style="border:none;border-top:solid #E1E1E1 1.0pt;padding:3.0pt 0cm 0cm 0cm"><p class="MsoNormal"><b><span lang="DE">Von:</span></b><span lang="DE"> Max Mustermann &lt;max@example.com&gt; <br><b>Gesendet:</b> Montag, 2. Dezember 2026 10:15<br><b>An:</b> Erika Musterfrau &lt;erika@example.com&gt;<br><b>Betreff:</b> Lieferung<o:p></o:p></span></p></div></div><p class="MsoNormal">Bitte schicken Sie die Lieferung nach München.<o:p></o:p></p></div></body></html>"#;
    let out = preprocess_parsed(
        ParsedInput {
            html: Some(html.to_string()),
            ..Default::default()
        },
        &PreprocessOptions::default(),
    );
    assert_reply_only(
        &out.body,
        "Bitte die Lieferung nach Berlin schicken",
        "Bitte schicken Sie",
    );
}

#[test]
fn test_french_outlook_web_html() {
    let out = preprocess(FR_EML).unwrap();
    assert_reply_only(
        &out.body,
        "Merci d'envoyer la livraison à Lyon, pas à Paris.",
        "Bonjour Camille",
    );
}

#[test]
fn test_spanish_outlook_desktop_html() {
    let out = preprocess(ES_EML).unwrap();
    assert_reply_only(
        &out.body,
        "Por favor, envía la entrega a Sevilla, no a Madrid.",
        "Hola Lucía",
    );
}

#[test]
fn test_english_outlook_desktop_html() {
    let out = preprocess(EN_EML).unwrap();
    assert_reply_only(
        &out.body,
        "Please ship the delivery to Leeds, not to London.",
        "Hi Jane",
    );
}

#[test]
fn test_english_outlook_for_mac_html_date_header() {
    let out = preprocess(MAC_EN_EML).unwrap();
    assert_reply_only(
        &out.body,
        "Please ship the delivery to Leeds, not to London.",
        "Hi Jane",
    );
}
