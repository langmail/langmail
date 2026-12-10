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

fn html_body(html: &str) -> String {
    preprocess_parsed(
        ParsedInput {
            html: Some(html.to_string()),
            ..Default::default()
        },
        &PreprocessOptions::default(),
    )
    .body
}

#[test]
fn test_new_outlook_html_date_header_localized() {
    for (from, date, to, subject) in [
        ("Von:", "Datum:", "An:", "Betreff:"),
        ("De&nbsp;:", "Date&nbsp;:", "À&nbsp;:", "Objet&nbsp;:"),
        ("De:", "Fecha:", "Para:", "Asunto:"),
    ] {
        let html = format!(
            r#"<html><body><div>Neuer Text.</div><hr style="display:inline-block;width:98%"><div id="divRplyFwdMsg"><b>{from}</b> Max &lt;max@example.com&gt;<br><b>{date}</b> 2. Dezember 2026 10:15<br><b>{to}</b> Erika &lt;erika@example.com&gt;<br><b>{subject}</b> Lieferung</div><div>Alter Text.</div></body></html>"#
        );
        let body = html_body(&html);
        assert_reply_only(&body, "Neuer Text.", "Alter Text.");
    }
}

#[test]
fn test_gmail_html_forward_kept() {
    let html = r#"<div dir="ltr">FYI.<br><br><div class="gmail_quote"><div dir="ltr" class="gmail_attr">---------- Forwarded message ---------<br>From: <strong class="gmail_sendername">John Sample</strong> <span>&lt;john@example.com&gt;</span><br>Date: Mon, Dec 2, 2026 at 10:15 AM<br>Subject: Delivery<br>To: Jane Example &lt;jane@example.com&gt;<br></div><br><br><div dir="ltr">Please ship it to London.</div></div></div>"#;
    let body = html_body(html);
    assert!(body.contains("FYI."), "body:\n{body}");
    assert!(
        body.contains("Date: Mon, Dec 2"),
        "header dropped, body:\n{body}"
    );
    assert!(body.contains("Please ship it to London."), "body:\n{body}");
}
