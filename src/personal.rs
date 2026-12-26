//! Contacts, SMS and call history, read through Android's own `content` tool and written in
//! formats other programs open: vCard, and the XML of the app "SMS Backup & Restore".

use crate::{
    backup::{Job, Phone},
    files,
};
use std::collections::{BTreeMap, HashMap, HashSet};

type Row<'a> = Vec<&'a str>;

/// Reads columns of a table. Only the last one may hold free text, because the tool does not
/// escape commas or line breaks. The row numbers show where the next row really starts.
fn query(
    phone: &Phone,
    job: &Job,
    uri: &str,
    columns: &[&str],
    filter: &str,
) -> Result<Vec<Vec<String>>, String> {
    let filter = if filter.is_empty() {
        String::new()
    } else {
        format!(" --where {}", files::quote(filter))
    };
    let script = format!(
        "content query --uri {uri} --projection {}{filter} 2>&1",
        columns.join(":")
    );
    let out = files::shell(phone, job, &script)?;
    if !out.starts_with("Row: ") && !out.starts_with("No result found") {
        return Err("This phone does not let Dockit read that".into());
    }
    Ok(rows(&out, columns)
        .into_iter()
        .map(|r| r.into_iter().map(String::from).collect())
        .collect())
}

fn rows<'a>(out: &'a str, columns: &[&str]) -> Vec<Row<'a>> {
    let mut found: Vec<Row> = vec![];
    let mut rest = out;
    while let Some(body) = rest.strip_prefix(&format!("Row: {} ", found.len())) {
        let next = format!("\nRow: {} {}=", found.len() + 1, columns[0]);
        let (row, after) = body
            .find(&next)
            .map_or((body.trim_end_matches('\n'), ""), |at| {
                (&body[..at], &body[at + 1..])
            });
        let mut values = vec![];
        let mut left = row;
        for (i, column) in columns.iter().enumerate() {
            left = left
                .strip_prefix(column)
                .and_then(|l| l.strip_prefix('='))
                .unwrap_or(left);
            let end = columns
                .get(i + 1)
                .and_then(|c| left.find(&format!(", {c}=")))
                .unwrap_or(left.len());
            let value = &left[..end];
            values.push(if value == "NULL" { "" } else { value });
            left = left[end..].strip_prefix(", ").unwrap_or("");
        }
        found.push(values);
        rest = after;
    }
    found
}

fn xml(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\n' | '\r' | '\t' => out += &format!("&#{};", c as u32),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

const XML: &str = "<?xml version='1.0' encoding='UTF-8' standalone='yes' ?>\n";

pub fn messages(phone: &Phone, job: &Job) -> Result<Vec<u8>, String> {
    let about = query(
        phone,
        job,
        "content://sms",
        &["_id", "date", "date_sent", "type", "read", "address"],
        "",
    )?;
    let bodies: HashMap<_, _> = query(phone, job, "content://sms", &["_id", "body"], "")?
        .into_iter()
        .map(|mut r| (std::mem::take(&mut r[0]), std::mem::take(&mut r[1])))
        .collect();
    Ok(messages_xml(&about, &bodies).into_bytes())
}

fn messages_xml(about: &[Vec<String>], bodies: &HashMap<String, String>) -> String {
    let mut out = format!("{XML}<smses count=\"{}\">\n", about.len());
    for m in about {
        let body = bodies.get(&m[0]).map_or("", |b| b);
        out += &format!(
            "  <sms protocol=\"0\" address=\"{}\" date=\"{}\" type=\"{}\" subject=\"null\" body=\"{}\" toa=\"null\" sc_toa=\"null\" service_center=\"null\" read=\"{}\" status=\"-1\" locked=\"0\" date_sent=\"{}\" />\n",
            xml(&m[5]),
            xml(&m[1]),
            xml(&m[3]),
            xml(body),
            xml(&m[4]),
            xml(&m[2]),
        );
    }
    out + "</smses>\n"
}

pub fn calls(phone: &Phone, job: &Job) -> Result<Vec<u8>, String> {
    let columns = [
        "_id",
        "date",
        "duration",
        "type",
        "presentation",
        "number",
        "name",
    ];
    let calls = query(phone, job, "content://call_log/calls", &columns, "")?;
    let mut out = format!("{XML}<calls count=\"{}\">\n", calls.len());
    for c in &calls {
        out += &format!(
            "  <call number=\"{}\" duration=\"{}\" date=\"{}\" type=\"{}\" presentation=\"{}\" contact_name=\"{}\" />\n",
            xml(&c[5]),
            xml(&c[2]),
            xml(&c[1]),
            xml(&c[3]),
            xml(&c[4]),
            xml(&c[6]),
        );
    }
    Ok((out + "</calls>\n").into_bytes())
}

const KIND: &str = "vnd.android.cursor.item/";

pub fn contacts(phone: &Phone, job: &Job) -> Result<Vec<u8>, String> {
    let uri = "content://com.android.contacts";
    let names = query(
        phone,
        job,
        &format!("{uri}/contacts"),
        &["_id", "display_name"],
        "",
    )?;
    let filter = [
        "name",
        "phone_v2",
        "email_v2",
        "postal-address_v2",
        "organization",
        "note",
        "website",
        "nickname",
        "contact_event",
    ]
    .map(|k| format!("mimetype='{KIND}{k}'"))
    .join(" OR ");
    let table = format!("{uri}/data");
    let mut data: Vec<Detail> = query(
        phone,
        job,
        &table,
        &["_id", "contact_id", "mimetype"],
        &filter,
    )?
    .into_iter()
    .map(|r| Detail {
        id: r[0].clone(),
        contact: r[1].clone(),
        kind: r[2].trim_start_matches(KIND).into(),
        values: Default::default(),
    })
    .collect();
    // One column at a time, because any of them can hold commas and line breaks.
    for column in 1..=10 {
        let name = format!("data{column}");
        let values: HashMap<_, _> = query(phone, job, &table, &["_id", &name], &filter)?
            .into_iter()
            .map(|mut r| (std::mem::take(&mut r[0]), std::mem::take(&mut r[1])))
            .collect();
        for d in &mut data {
            d.values[column] = values.get(&d.id).cloned().unwrap_or_default();
        }
    }
    Ok(vcards(&names, &data).into_bytes())
}

#[derive(Default)]
struct Detail {
    id: String,
    contact: String,
    kind: String,
    /// data1 to data10, at their own number.
    values: [String; 11],
}

// shortcut: no photos and no custom labels, add them if someone misses them.
fn vcards(names: &[Vec<String>], data: &[Detail]) -> String {
    let text = |t: &str| {
        t.replace('\\', "\\\\")
            .replace(['\r'], "")
            .replace('\n', "\\n")
            .replace(',', "\\,")
            .replace(';', "\\;")
    };
    let mut by_contact: BTreeMap<&str, Vec<&Detail>> = BTreeMap::new();
    for d in data {
        by_contact.entry(&d.contact).or_default().push(d);
    }
    let mut out = String::new();
    for name in names {
        let (mut lines, mut seen) = (vec![], HashSet::new());
        let mut structured = None;
        for d in by_contact.get(name[0].as_str()).into_iter().flatten() {
            let v = |i: usize| text(&d.values[i]);
            let all = |parts: &[usize]| parts.iter().map(|&i| v(i)).collect::<Vec<_>>().join(";");
            let line = match d.kind.as_str() {
                "name" => {
                    structured.get_or_insert_with(|| format!("N:{}", all(&[3, 2, 5, 4, 6])));
                    continue;
                }
                "phone_v2" => {
                    let kind = match d.values[2].as_str() {
                        "1" => "HOME",
                        "2" => "CELL",
                        "3" => "WORK",
                        "4" => "FAX,WORK",
                        "5" => "FAX,HOME",
                        "6" => "PAGER",
                        _ => "VOICE",
                    };
                    format!("TEL;TYPE={kind}:{}", v(1))
                }
                "email_v2" => {
                    let kind = match d.values[2].as_str() {
                        "1" => ";TYPE=HOME",
                        "2" => ";TYPE=WORK",
                        _ => "",
                    };
                    format!("EMAIL{kind}:{}", v(1))
                }
                "postal-address_v2" => {
                    let kind = match d.values[2].as_str() {
                        "1" => ";TYPE=HOME",
                        "2" => ";TYPE=WORK",
                        _ => "",
                    };
                    format!("ADR{kind}:{}", all(&[5, 6, 4, 7, 8, 9, 10]))
                }
                "organization" => {
                    if !d.values[4].is_empty() {
                        lines.push(format!("TITLE:{}", v(4)));
                    }
                    format!("ORG:{}", all(&[1, 5]))
                }
                "note" => format!("NOTE:{}", v(1)),
                "website" => format!("URL:{}", v(1)),
                "nickname" => format!("NICKNAME:{}", v(1)),
                "contact_event" if d.values[2] == "3" => format!("BDAY:{}", v(1)),
                _ => continue,
            };
            let empty = line
                .split_once(':')
                .is_none_or(|(_, value)| value.trim_matches(';').is_empty());
            // Several accounts often hold the same number.
            if !empty && seen.insert(line.clone()) {
                lines.push(line);
            }
        }
        out += &format!(
            "BEGIN:VCARD\r\nVERSION:3.0\r\n{}\r\nFN:{}\r\n",
            structured.unwrap_or_else(|| format!("N:{};;;;", text(&name[1]))),
            text(&name[1])
        );
        for line in lines {
            out += &line;
            out += "\r\n";
        }
        out += "END:VCARD\r\n";
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_text_with_commas_and_lines_stays_whole() {
        let out = "Row: 0 _id=7, type=1, body=Hi, type=2\nRow: 9 _id=x\nbye\nRow: 1 _id=8, type=2, body=NULL\n";
        assert_eq!(
            rows(out, &["_id", "type", "body"]),
            [
                vec!["7", "1", "Hi, type=2\nRow: 9 _id=x\nbye"],
                vec!["8", "2", ""]
            ]
        );
        assert!(rows("No result found.\n", &["_id"]).is_empty());
    }

    #[test]
    fn messages_are_safe_xml() {
        let about = vec![
            ["1", "1700000000000", "0", "1", "1", "+1 \"A&B\""]
                .map(String::from)
                .to_vec(),
        ];
        let out = messages_xml(
            &about,
            &HashMap::from([("1".into(), "a<b>\nπ😀\u{1}".into())]),
        );
        assert!(out.contains("count=\"1\"") && out.contains("address=\"+1 &quot;A&amp;B&quot;\""));
        assert!(out.contains("body=\"a&lt;b&gt;&#10;π😀\""));
    }

    #[test]
    fn contacts_become_vcards_without_repeats() {
        let detail = |kind: &str, set: &[(usize, &str)]| {
            let mut d = Detail {
                contact: "5".into(),
                kind: kind.into(),
                ..Default::default()
            };
            for (i, v) in set {
                d.values[*i] = v.to_string();
            }
            d
        };
        let phone = || detail("phone_v2", &[(1, "+44 1"), (2, "2")]);
        let out = vcards(
            &[
                vec!["5".into(), "Ann Lee; Ltd".into()],
                vec!["6".into(), "Bo".into()],
            ],
            &[
                detail("name", &[(2, "Ann"), (3, "Lee")]),
                phone(),
                phone(),
                detail("note", &[(1, "a,b\nc")]),
                detail("website", &[]),
            ],
        );
        assert_eq!(
            out,
            "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Lee;Ann;;;\r\nFN:Ann Lee\\; Ltd\r\nTEL;TYPE=CELL:+44 1\r\nNOTE:a\\,b\\nc\r\nEND:VCARD\r\nBEGIN:VCARD\r\nVERSION:3.0\r\nN:Bo;;;;\r\nFN:Bo\r\nEND:VCARD\r\n"
        );
    }
}
