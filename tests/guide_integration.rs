//! End-to-end integration tests using synthetic binary-valid Norton Guide (.ng) files.
//!
//! Verifies `NortonGuide`, `Header::open`, `LoadedEntry`, 32-bit `SeeAlso` links,
//! `GuideDirectory` registration/folder scanning, and non-blocking `SearchManager` execution.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use guides::guide_engine::{EntryKind, LoadedEntry, display_title};
use guides::search::{SearchEvent, SearchManager, SearchRequest, SearchScope};
use guides::storage::GuideDirectory;
use norton_guide::{Header, NortonGuide};

fn encrypt_bytes(data: &[u8]) -> Vec<u8> {
    data.iter().map(|b| b ^ 0x1A).collect()
}

fn push_enc_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&encrypt_bytes(&v.to_le_bytes()));
}

fn push_enc_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&encrypt_bytes(&v.to_le_bytes()));
}

fn push_enc_strz(buf: &mut Vec<u8>, s: &str) {
    let mut raw = s.as_bytes().to_vec();
    raw.push(0);
    buf.extend_from_slice(&encrypt_bytes(&raw));
}

fn pad_fixed(s: &str, len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    let bytes = s.as_bytes();
    let n = bytes.len().min(len);
    out[..n].copy_from_slice(&bytes[..n]);
    out
}

/// Build a valid binary Norton Guide containing:
/// - 1 menu ("Topics" -> "Overview")
/// - 1 Short entry with 2 linked lines pointing to Long entry 1 and Long entry 2
/// - Long entry 1 with DOS colour attributes (`^a1E`, `^b`) and a See Also link to Long entry 2
/// - Long entry 2 with `previous` pointing back to Long entry 1
fn build_sample_ng(title: &str, extra_keyword: &str) -> Vec<u8> {
    let mut out = Vec::new();

    // 1. Header (378 bytes)
    out.extend_from_slice(&0x474Eu16.to_le_bytes()); // "NG" magic
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&1u16.to_le_bytes()); // 1 menu
    out.extend_from_slice(&pad_fixed(title, 40));
    out.extend_from_slice(&pad_fixed("Credit line 1", 66));
    out.extend_from_slice(&pad_fixed("Credit line 2", 66));
    out.extend_from_slice(&pad_fixed("", 66));
    out.extend_from_slice(&pad_fixed("", 66));
    out.extend_from_slice(&pad_fixed("", 66));

    // Reserve menu (we'll patch menu prompt offset once short_offset is known)
    let menu_start = out.len();
    let mut menu_buf = Vec::new();
    push_enc_u16(&mut menu_buf, 2); // EntryType::Menu
    push_enc_u16(&mut menu_buf, 0); // size (unused by reader)
    push_enc_u16(&mut menu_buf, 2); // count + 1 => 1 prompt
    menu_buf.extend_from_slice(&encrypt_bytes(&[0u8; 20]));
    let menu_offset_pos = menu_start + menu_buf.len();
    push_enc_u32(&mut menu_buf, 0); // placeholder for short_offset
    menu_buf.extend_from_slice(&encrypt_bytes(&[0u8; 2 * 8])); // (count + 1) * 8
    push_enc_strz(&mut menu_buf, "Topics");
    push_enc_strz(&mut menu_buf, "Overview");
    menu_buf.push(0x1A); // 1 reserved byte
    out.extend_from_slice(&menu_buf);

    let short_offset = out.len() as u32;
    // Patch menu offset to point to short_offset
    out[menu_offset_pos..menu_offset_pos + 4]
        .copy_from_slice(&encrypt_bytes(&short_offset.to_le_bytes()));

    // Pre-build short entry payload (need long1_offset & long2_offset -> build with placeholders first)
    let short_lines = [
        format!(" ^bAlphaFunc()^b   First function ({extra_keyword})"),
        " ^a1EBetaFunc()^a1E    Second function".to_string(),
    ];
    let mut short_payload = Vec::new();
    let short_link0_rel = short_payload.len() + 2;
    push_enc_u16(&mut short_payload, 0);
    push_enc_u32(&mut short_payload, 0); // placeholder long1_offset
    let short_link1_rel = short_payload.len() + 2;
    push_enc_u16(&mut short_payload, 0);
    push_enc_u32(&mut short_payload, 0); // placeholder long2_offset
    for line in &short_lines {
        push_enc_strz(&mut short_payload, line);
    }

    // Write Short entry header (26 bytes) + payload
    let short_payload_start = out.len() + 26;
    push_enc_u16(&mut out, 0); // Short
    push_enc_u16(&mut out, short_payload.len() as u16);
    push_enc_u16(&mut out, short_lines.len() as u16);
    push_enc_u16(&mut out, 0); // has_see_also = false
    push_enc_u16(&mut out, 0xFFFF); // parent line
    push_enc_u32(&mut out, 0xFFFFFFFF); // parent offset
    push_enc_u16(&mut out, 0); // parent menu
    push_enc_u16(&mut out, 0); // parent prompt
    push_enc_u32(&mut out, 0xFFFFFFFF); // previous
    push_enc_u32(&mut out, 0xFFFFFFFF); // next (patched later)
    let short_next_pos = out.len() - 4;
    out.extend_from_slice(&short_payload);

    let long1_offset = out.len() as u32;

    // Build Long entry 1 payload (with SeeAlso pointing to long2_offset)
    let long1_lines = [
        " ^bAlphaFunc()^b".to_string(),
        format!(" ^a1EDescription:^a1E Demonstrates {extra_keyword} in DOS colour."),
    ];
    let mut long1_payload = Vec::new();
    for line in &long1_lines {
        push_enc_strz(&mut long1_payload, line);
    }
    // SeeAlso section: 1 item pointing to long2_offset
    push_enc_u16(&mut long1_payload, 1);
    let see_also_offset_rel = long1_payload.len();
    push_enc_u32(&mut long1_payload, 0); // placeholder long2_offset
    push_enc_strz(&mut long1_payload, "BetaFunc()");

    let long1_payload_start = out.len() + 26;
    push_enc_u16(&mut out, 1); // Long
    push_enc_u16(&mut out, long1_payload.len() as u16);
    push_enc_u16(&mut out, long1_lines.len() as u16);
    push_enc_u16(&mut out, 1); // has_see_also = true
    push_enc_u16(&mut out, 0); // parent line 0
    push_enc_u32(&mut out, short_offset); // parent offset
    push_enc_u16(&mut out, 0);
    push_enc_u16(&mut out, 0);
    push_enc_u32(&mut out, 0xFFFFFFFF); // previous
    push_enc_u32(&mut out, 0xFFFFFFFF); // next (patched to long2_offset)
    let long1_next_pos = out.len() - 4;
    out.extend_from_slice(&long1_payload);

    let long2_offset = out.len() as u32;

    // Build Long entry 2 payload (no see also)
    let long2_lines = [
        " ^bBetaFunc()^b".to_string(),
        " Companion routine with ^uunderlined^u and ^rreversed^r text.".to_string(),
    ];
    let mut long2_payload = Vec::new();
    for line in &long2_lines {
        push_enc_strz(&mut long2_payload, line);
    }

    push_enc_u16(&mut out, 1); // Long
    push_enc_u16(&mut out, long2_payload.len() as u16);
    push_enc_u16(&mut out, long2_lines.len() as u16);
    push_enc_u16(&mut out, 0); // has_see_also = false
    push_enc_u16(&mut out, 1); // parent line 1
    push_enc_u32(&mut out, short_offset);
    push_enc_u16(&mut out, 0);
    push_enc_u16(&mut out, 0);
    push_enc_u32(&mut out, long1_offset); // previous
    push_enc_u32(&mut out, 0xFFFFFFFF); // next
    out.extend_from_slice(&long2_payload);

    // Patch offsets
    out[short_payload_start + short_link0_rel..short_payload_start + short_link0_rel + 4]
        .copy_from_slice(&encrypt_bytes(&long1_offset.to_le_bytes()));
    out[short_payload_start + short_link1_rel..short_payload_start + short_link1_rel + 4]
        .copy_from_slice(&encrypt_bytes(&long2_offset.to_le_bytes()));
    out[short_next_pos..short_next_pos + 4]
        .copy_from_slice(&encrypt_bytes(&long1_offset.to_le_bytes()));
    out[long1_next_pos..long1_next_pos + 4]
        .copy_from_slice(&encrypt_bytes(&long2_offset.to_le_bytes()));
    out[long1_payload_start + see_also_offset_rel..long1_payload_start + see_also_offset_rel + 4]
        .copy_from_slice(&encrypt_bytes(&long2_offset.to_le_bytes()));

    out
}

fn write_ng(path: &Path, title: &str, keyword: &str) {
    fs::write(path, build_sample_ng(title, keyword)).unwrap();
}

#[test]
fn norton_guide_reads_menus_short_long_and_see_also() {
    let dir = tempfile::tempdir().unwrap();
    let ng_path = dir.path().join("sample.ng");
    write_ng(&ng_path, "Sample Guide", "clipper");

    assert!(NortonGuide::is_guide(&ng_path));
    let header = Header::open(&ng_path).unwrap();
    assert_eq!(display_title(header.title(), &ng_path), "Sample Guide");
    assert_eq!(header.menu_count(), 1);

    let mut guide = NortonGuide::open(&ng_path).unwrap();
    assert_eq!(display_title(guide.title(), &ng_path), "Sample Guide");
    assert_eq!(guide.menus().len(), 1);
    assert_eq!(guide.menus()[0].title(), "Topics");
    assert_eq!(guide.menus()[0].items()[0].text, "Overview");

    let short = LoadedEntry::from_entry(guide.load_first().unwrap());
    assert_eq!(short.kind, EntryKind::Short);
    assert_eq!(short.lines.len(), 2);
    assert!(short.lines[0].plain.contains("AlphaFunc()"));
    let long1_off = short.lines[0].link_offset.expect("short line 0 link");
    let long2_off = short.lines[1].link_offset.expect("short line 1 link");

    let long1 = LoadedEntry::from_entry(guide.load_at(long1_off as u64).unwrap());
    assert_eq!(long1.kind, EntryKind::Long);
    assert_eq!(long1.next, Some(long2_off));
    assert_eq!(long1.previous, None);
    assert_eq!(long1.parent.offset, Some(short.offset as u32));
    assert_eq!(long1.see_also.len(), 1);
    assert_eq!(long1.see_also[0].text, "BetaFunc()");
    assert_eq!(long1.see_also[0].offset, Some(long2_off));

    let long2 = LoadedEntry::from_entry(guide.load_at(long2_off as u64).unwrap());
    assert_eq!(long2.kind, EntryKind::Long);
    assert_eq!(long2.previous, Some(long1_off));
    assert_eq!(long2.next, None);

    // Out-of-bounds offset fails cleanly instead of panicking.
    assert!(guide.load_at(999_999).is_err());

    // NortonGuide::entries visits all 3 entries cleanly and terminates at EOF.
    let entries: Vec<_> = guide.entries().unwrap().collect::<Result<_, _>>().unwrap();
    assert_eq!(entries.len(), 3);
    assert!(entries[0].is_short());
    assert!(entries[1].is_long());
    assert!(entries[2].is_long());
}

#[test]
fn directory_scan_and_background_search_stream_results() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("nested");
    fs::create_dir_all(&sub).unwrap();

    let g1 = dir.path().join("one.ng");
    let g2 = sub.join("two.ng");
    let bad = dir.path().join("not_a_guide.ng");
    write_ng(&g1, "Guide One", "emerald");
    write_ng(&g2, "Guide Two", "sapphire");
    fs::write(&bad, b"not a valid norton guide").unwrap();

    let mut directory = GuideDirectory::default();
    let (added, skipped) = directory.add_folder(dir.path());
    assert_eq!(added, 2);
    assert_eq!(skipped, 1);
    assert_eq!(directory.guides.len(), 2);

    // Deduplication on re-add
    assert!(!directory.add_file(&g1).unwrap());

    // Non-blocking directory-wide search for "BetaFunc" across both guides (Long only)
    let mut mgr = SearchManager::new();
    let req = SearchRequest {
        query: "BetaFunc".into(),
        scope: SearchScope::Directory(directory.guides.clone()),
        case_sensitive: true,
        use_regex: false,
        include_short: false,
        include_long: true,
    };
    mgr.start(req, || {}).unwrap();

    let mut hits = Vec::new();
    let mut finished = false;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !finished && Instant::now() < deadline {
        for ev in mgr.poll() {
            match ev {
                SearchEvent::HitBatch { hits: batch, .. } => hits.extend(batch),
                SearchEvent::Finished { cancelled, .. } => {
                    assert!(!cancelled);
                    finished = true;
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    assert!(finished, "background search did not finish in time");
    assert_eq!(hits.len(), 2);
    assert!(hits.iter().all(|h| h.entry_kind == EntryKind::Long));
}
