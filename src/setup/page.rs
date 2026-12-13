//! Setup page HTML and request handling (ADR 0001). Platform-independent;
//! the device's HTTP server only moves bytes to and from these functions.
//!
//! The page never contains the stored Wi-Fi password: the password input is
//! always rendered empty, and an empty password keeps the stored one (see
//! [`form::validate`]).

use std::fmt::Write as _;

use crate::config::Brightness;
use crate::storage::{KeyValueStore, Storage};

use super::form::{self, Field, FieldErrors, FormInput, MAX_BODY_BYTES};

/// Reply to a form submission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostReply {
    /// The configuration was saved; the caller ends the session and reboots.
    Saved(String),
    /// Validation failed; the form is shown again with inline errors.
    Invalid(String),
    /// The body exceeds [`MAX_BODY_BYTES`]; nothing was parsed.
    TooLarge(String),
}

impl PostReply {
    pub fn status(&self) -> u16 {
        match self {
            Self::Saved(_) => 200,
            Self::Invalid(_) => 400,
            Self::TooLarge(_) => 413,
        }
    }

    pub fn html(&self) -> &str {
        match self {
            Self::Saved(html) | Self::Invalid(html) | Self::TooLarge(html) => html,
        }
    }
}

/// Renders the form prefilled with the stored configuration, if any.
pub fn get<S: KeyValueStore>(storage: &mut Storage<S>) -> anyhow::Result<String> {
    let stored = storage.load_config()?;
    let input = FormInput::from_config(stored.as_ref());
    let stored_ssid = stored.as_ref().map(|c| c.wifi().ssid());
    Ok(form_page(&input, stored_ssid, &FieldErrors::default()))
}

/// Handles a submitted form: saves a valid configuration, or renders the
/// form again with inline errors. Errors only on storage failures.
pub fn post<S: KeyValueStore>(storage: &mut Storage<S>, body: &[u8]) -> anyhow::Result<PostReply> {
    if body.len() > MAX_BODY_BYTES {
        return Ok(PostReply::TooLarge(message_page(
            "Request too large",
            "The submitted form is too large.",
        )));
    }
    let stored = storage.load_config()?;
    let mut input = FormInput::parse(body);
    match form::validate(&input, stored.as_ref()) {
        Ok(config) => {
            storage.save_config(&config)?;
            Ok(PostReply::Saved(message_page(
                "Settings saved",
                "The device will now restart and connect to your Wi-Fi network. \
                 You can close this page.",
            )))
        }
        Err(errors) => {
            // Never echo a password back, not even the one just typed.
            input.password.clear();
            let stored_ssid = stored.as_ref().map(|c| c.wifi().ssid());
            Ok(PostReply::Invalid(form_page(&input, stored_ssid, &errors)))
        }
    }
}

const STYLE: &str = "body{font-family:sans-serif;margin:0 auto;max-width:28em;padding:1em}\
label{display:block;margin-top:1em;font-weight:bold}\
input,select{box-sizing:border-box;width:100%;padding:.5em;font-size:1em}\
.row{display:flex;gap:1em}.row>div{flex:1}\
.hint{color:#555;font-size:.9em}.error{color:#b00020;font-size:.9em}\
button{margin-top:1.5em;width:100%;padding:.75em;font-size:1em}";

fn head(out: &mut String, title: &str) {
    let _ = write!(
        out,
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{title}</title><style>{STYLE}</style></head><body><h1>{title}</h1>"
    );
}

fn message_page(title: &str, message: &str) -> String {
    let mut out = String::new();
    head(&mut out, title);
    let _ = write!(out, "<p>{}</p></body></html>", escape(message));
    out
}

/// Renders the form with `input` as values and `errors` inline.
fn form_page(input: &FormInput, stored_ssid: Option<&str>, errors: &FieldErrors) -> String {
    let mut out = String::with_capacity(4096);
    head(&mut out, "Weather Stick setup");
    if !errors.is_empty() {
        out.push_str("<p class=\"error\">Please correct the fields marked below.</p>");
    }
    out.push_str("<form method=\"post\" action=\"/\" accept-charset=\"utf-8\">");

    out.push_str("<h2>Wi-Fi</h2>");
    if let Some(ssid) = stored_ssid {
        let _ = write!(
            out,
            "<p class=\"hint\">Stored network: {}</p>",
            escape(ssid)
        );
    }
    text_input(
        &mut out,
        errors,
        Field::Ssid,
        "Network name (SSID)",
        &input.ssid,
        "maxlength=\"32\" required autocapitalize=\"none\" autocorrect=\"off\"",
    );
    let password_hint = if stored_ssid.is_some() {
        "Leave empty to keep the stored password for the same network. \
         For another network, leave empty only if it is open."
    } else {
        "Leave empty for an open network."
    };
    label(&mut out, Field::Password, "Password");
    let _ = write!(
        out,
        "<input type=\"password\" id=\"password\" name=\"password\" value=\"\" \
         maxlength=\"64\" autocomplete=\"new-password\">\
         <div class=\"hint\">{password_hint}</div>"
    );
    error(&mut out, errors, Field::Password);

    out.push_str("<h2>Location</h2><div class=\"row\"><div>");
    text_input(
        &mut out,
        errors,
        Field::Latitude,
        "Latitude",
        &input.latitude,
        "inputmode=\"decimal\" placeholder=\"35.68\" required",
    );
    out.push_str("</div><div>");
    text_input(
        &mut out,
        errors,
        Field::Longitude,
        "Longitude",
        &input.longitude,
        "inputmode=\"decimal\" placeholder=\"139.69\" required",
    );
    out.push_str("</div></div>");
    text_input(
        &mut out,
        errors,
        Field::Timezone,
        "Timezone (IANA name)",
        &input.timezone,
        "maxlength=\"64\" placeholder=\"Asia/Tokyo\" required autocapitalize=\"none\" \
         autocorrect=\"off\"",
    );

    out.push_str("<h2>Display</h2>");
    let levels: Vec<u8> = (Brightness::MIN..=Brightness::MAX).collect();
    select(
        &mut out,
        errors,
        Field::Brightness,
        "Brightness (1 = dimmest)",
        &input.brightness,
        &levels,
    );
    let hours: Vec<u8> = (0..=23).collect();
    out.push_str("<div class=\"row\"><div>");
    select(
        &mut out,
        errors,
        Field::ActiveStartHour,
        "Active from",
        &input.active_start_hour,
        &hours,
    );
    out.push_str("</div><div>");
    select(
        &mut out,
        errors,
        Field::ActiveEndHour,
        "Active until",
        &input.active_end_hour,
        &hours,
    );
    out.push_str(
        "</div></div><div class=\"hint\">Hours of the day (0-23). The display is \
         on from the start hour until, but not including, the end hour; equal \
         hours mean always on.</div>\
         <button type=\"submit\">Save and restart</button></form></body></html>",
    );
    out
}

fn label(out: &mut String, field: Field, text: &str) {
    let _ = write!(out, "<label for=\"{0}\">{text}</label>", field.name());
}

fn error(out: &mut String, errors: &FieldErrors, field: Field) {
    if let Some(message) = errors.get(field) {
        let _ = write!(
            out,
            "<div class=\"error\" id=\"{}-error\">{}</div>",
            field.name(),
            escape(message)
        );
    }
}

fn text_input(
    out: &mut String,
    errors: &FieldErrors,
    field: Field,
    text: &str,
    value: &str,
    attributes: &str,
) {
    label(out, field, text);
    let _ = write!(
        out,
        "<input type=\"text\" id=\"{0}\" name=\"{0}\" value=\"{1}\" {attributes}>",
        field.name(),
        escape(value)
    );
    error(out, errors, field);
}

/// A `<select>` of `options`. A current value outside them (e.g. from a
/// rejected submission) is added as an extra option, so it is shown with
/// its error instead of silently replaced.
fn select(
    out: &mut String,
    errors: &FieldErrors,
    field: Field,
    text: &str,
    value: &str,
    options: &[u8],
) {
    label(out, field, text);
    let _ = write!(out, "<select id=\"{0}\" name=\"{0}\">", field.name());
    if !options.iter().any(|option| option.to_string() == value) {
        let _ = write!(
            out,
            "<option value=\"{0}\" selected>{0}</option>",
            escape(value)
        );
    }
    for option in options {
        let selected = if option.to_string() == value {
            " selected"
        } else {
            ""
        };
        let _ = write!(
            out,
            "<option value=\"{option}\"{selected}>{option}</option>"
        );
    }
    out.push_str("</select>");
    error(out, errors, field);
}

/// Escapes text for HTML element content and quoted attribute values.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}
