// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The repository's README stays current: it links every user guide page, its relative links and
//! images exist, and its Install section names every kind of release download.

use std::path::PathBuf;

use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};

/// The kinds of file a release offers for download, by the end of their names.
const DOWNLOADS: [&str; 4] = ["setup.exe", ".deb", ".rpm", "linux-x86_64.tar.gz"];

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo().join(path))
        .unwrap_or_else(|e| panic!("reading {path}: {e}"))
        .replace("\r\n", "\n")
}

/// The destinations of every link and image in a Markdown text.
fn destinations(markdown: &str) -> Vec<String> {
    Parser::new(markdown)
        .filter_map(|event| match event {
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                Some(dest_url.to_string())
            }
            _ => None,
        })
        .collect()
}

/// The text of the `## title` section, up to the next heading of level 1 or 2.
fn section<'a>(markdown: &'a str, title: &str) -> &'a str {
    let mut heading: Option<(usize, String)> = None;
    let mut start = None;
    for (event, range) in Parser::new(markdown).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) if level <= HeadingLevel::H2 => {
                if let Some(start) = start {
                    return &markdown[start..range.start];
                }
                heading = Some((range.start, String::new()));
            }
            Event::Text(text) => {
                if let Some((_, name)) = heading.as_mut() {
                    name.push_str(&text);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((at, name)) = heading.take()
                    && name == title
                {
                    start = Some(at);
                }
            }
            _ => {}
        }
    }
    let start = start.unwrap_or_else(|| panic!("README.md has no \"## {title}\" section"));
    &markdown[start..]
}

#[test]
fn readme_links_every_guide_page() {
    let pages = destinations(&read("docs/guide/SUMMARY.md"));
    assert!(pages.len() > 10, "SUMMARY.md lists only {pages:?}");
    let linked: Vec<String> = destinations(&read("README.md"))
        .into_iter()
        .map(|dest| dest.split('#').next().unwrap_or_default().to_string())
        .collect();
    let missing: Vec<String> = pages
        .iter()
        .map(|page| format!("docs/guide/{page}"))
        .filter(|path| !linked.contains(path))
        .collect();
    assert!(missing.is_empty(), "README.md does not link: {missing:#?}");
}

#[test]
fn readme_relative_links_and_images_exist() {
    let broken: Vec<String> = destinations(&read("README.md"))
        .into_iter()
        .filter(|dest| {
            !dest.starts_with("https://")
                && !dest.starts_with("http://")
                && !dest.starts_with("mailto:")
                && !dest.starts_with('#')
        })
        .filter(|dest| {
            let path = dest.split('#').next().unwrap_or_default();
            path.is_empty() || path.starts_with('/') || !repo().join(path).exists()
        })
        .collect();
    assert!(broken.is_empty(), "README.md links nowhere: {broken:#?}");
}

#[test]
fn readme_install_section_covers_every_download() {
    let readme = read("README.md");
    let install = section(&readme, "Install");
    let needed = DOWNLOADS.iter().copied().chain([
        "SHA256SUMS",
        "https://github.com/subspacesystems/drydock/releases/latest",
        "SmartScreen",
        "Get-FileHash",
        "sha256sum",
        "apt install ./drydock_",
        "dnf install ./drydock-",
        "zypper install ./drydock-",
        "apt remove drydock",
        "dnf remove drydock",
        "zypper remove drydock",
        "-macos-universal.dmg",
    ]);
    let missing: Vec<&str> = needed.filter(|text| !install.contains(text)).collect();
    assert!(
        missing.is_empty(),
        "README.md's Install section lacks: {missing:#?}"
    );
}

/// A new or renamed release file in the workflow fails here, so the README gets updated too.
#[test]
fn release_workflow_publishes_the_downloads_the_readme_names() {
    let workflow = read(".github/workflows/release.yml").replace("\\\n", " ");
    let line = workflow
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("sha256sum ") && line.ends_with("> SHA256SUMS"))
        .expect("release.yml writes SHA256SUMS with sha256sum");
    let files: Vec<String> = line
        .trim_start_matches("sha256sum ")
        .trim_end_matches("> SHA256SUMS")
        .split_whitespace()
        .map(|word| word.replace('"', ""))
        // The install notes travel with the installer; they are not a download of their own.
        .filter(|word| word != "INSTALL.txt")
        .collect();
    for file in &files {
        assert!(
            DOWNLOADS.iter().any(|kind| file.ends_with(kind)),
            "release.yml publishes {file}, a kind of download the README test does not know"
        );
    }
    for kind in DOWNLOADS {
        assert!(
            files.iter().any(|file| file.ends_with(kind)),
            "release.yml no longer publishes a {kind}: {files:?}"
        );
    }
}
