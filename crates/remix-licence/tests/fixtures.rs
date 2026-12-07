// The checker over the fixtures: one failing fixture per check, one warning fixture per warning, and the good package.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The checker over the fixtures.

mod common;

use std::fs;

use common::{Fixture, codes, copy_dir, fixtures, tiny_pe};
use remix_licence::{PackageInput, RecipeFacts, UserFile};

fn only_failure(name: &str, code: &str, subject: &str) {
	let report = Fixture::named(name).run();
	assert_eq!(
		codes(&report.failures),
		[code],
		"{name}: {:#?}",
		report.failures
	);
	assert_eq!(report.failures[0].subject, subject, "{name}");
	assert!(!report.failures[0].text.is_empty());
	assert!(report.warnings.is_empty(), "{name}: {:#?}", report.warnings);
}

fn warns(name: &str, code: &str, subject: &str) {
	let report = Fixture::named(name).run();
	assert!(report.failures.is_empty(), "{name}: {:#?}", report.failures);
	assert!(
		report
			.warnings
			.iter()
			.any(|w| w.code == code && w.subject == subject),
		"{name}: {:#?}",
		report.warnings
	);
	assert!(report.is_ok());
}

#[test]
fn the_good_package_passes_and_matches_its_golden() {
	let report = Fixture::named("good").run();
	assert!(report.failures.is_empty(), "{:#?}", report.failures);
	assert!(report.warnings.is_empty(), "{:#?}", report.warnings);
	let json = serde_json::to_string_pretty(&report).unwrap() + "\n";
	let golden = fixtures().join("good/report.golden.json");
	if std::env::var_os("RMX_UPDATE_GOLDEN").is_some() {
		fs::write(&golden, &json).unwrap();
	}
	assert_eq!(
		json,
		fs::read_to_string(&golden).unwrap(),
		"run with RMX_UPDATE_GOLDEN=1 to rewrite it"
	);
}

#[test]
fn each_check_has_a_fixture_that_fails_with_exactly_that_code() {
	only_failure("fail-LIC-TEXT", "LIC-TEXT", "LICENSES/COPYING");
	only_failure("fail-LIC-UNKNOWN", "LIC-UNKNOWN", "mystery/odd.bin");
	only_failure(
		"fail-LIC-CREDIT",
		"LIC-CREDIT",
		"reactos/Web/Wallpaper/Ember.bmp",
	);
	only_failure("fail-LIC-SOURCE", "LIC-SOURCE", "SOURCE.txt");
	only_failure(
		"fail-LIC-PACKAGED",
		"LIC-PACKAGED",
		"source/reactos-synthetic.tar",
	);
	only_failure("fail-LIC-MATCH", "LIC-MATCH", "README-AFTERGLOW.txt");
	only_failure("fail-LIC-UNOFFICIAL", "LIC-UNOFFICIAL", "REMIX-README.txt");
}

#[test]
fn every_check_code_has_a_fixture() {
	for check in remix_licence::Check::ALL {
		assert!(
			fixtures().join(format!("fail-{}", check.code())).is_dir(),
			"{}",
			check.code()
		);
	}
	for warning in remix_licence::Warning::ALL {
		assert!(
			fixtures().join(format!("warn-{}", warning.code())).is_dir(),
			"{}",
			warning.code()
		);
	}
}

#[test]
fn each_warning_has_a_fixture_that_warns_and_never_fails() {
	warns(
		"warn-WARN-UNDECLARED",
		"WARN-UNDECLARED",
		"files/Sunset/EXTRA.DAT",
	);
	warns("warn-WARN-NO-SOURCE", "WARN-NO-SOURCE", "sunset-tools");
	warns("warn-WARN-CONTACT", "WARN-CONTACT", "remix.contact");
	warns(
		"warn-WARN-NONCOMMERCIAL",
		"WARN-NONCOMMERCIAL",
		"sunset-tools",
	);
	warns(
		"warn-WARN-LICENCE-UNKNOWN",
		"WARN-LICENCE-UNKNOWN",
		"sunset-tools",
	);
	warns(
		"warn-WARN-MICROSOFT",
		"WARN-MICROSOFT",
		"files/Sunset/MSVCR120.DLL",
	);
}

#[test]
fn warnings_work_before_a_build_from_facts_and_an_inventory() {
	let fixture = Fixture::named("warn-WARN-CONTACT");
	let inventory = remix_licence::read_inventory(&fixture.package()).unwrap();
	let found = remix_licence::warnings(&fixture.facts, &inventory);
	assert_eq!(codes(&found), ["WARN-CONTACT"]);
}

fn run_in(
	dir: &std::path::Path,
	from: &str,
	change: impl FnOnce(&Fixture),
) -> remix_licence::Report {
	let fixture = Fixture::copied(from, dir);
	change(&fixture);
	fixture.resum();
	fixture.run()
}

#[test]
fn a_text_that_is_not_the_recorded_one_fails_lic_text() {
	let dir = tempfile::tempdir().unwrap();
	let report = run_in(dir.path(), "good", |fixture| {
		fs::write(
			fixture.package().join("LICENSES/LICENSE-MIT"),
			"Not the MIT text.\n",
		)
		.unwrap();
		fs::write(
			fixture.root.join("disc-notices/LICENSES/LICENSE-MIT"),
			"Not the MIT text.\n",
		)
		.unwrap();
	});
	assert_eq!(
		codes(&report.failures),
		["LIC-TEXT", "LIC-TEXT"],
		"{:#?}",
		report.failures
	);
	assert!(report.failures[0].text.contains("SHA-256"));
}

#[test]
fn a_file_covered_by_two_components_fails_and_an_override_settles_it() {
	let dir = tempfile::tempdir().unwrap();
	let report = run_in(dir.path(), "good", |fixture| {
		let path = fixture.package().join("inventory.json");
		let mut inventory: serde_json::Value =
			serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
		inventory["files"] = serde_json::json!([]);
		fs::write(&path, serde_json::to_vec_pretty(&inventory).unwrap()).unwrap();
	});
	let subjects: Vec<&str> = report.failures.iter().map(|f| f.subject.as_str()).collect();
	assert_eq!(
		report
			.failures
			.iter()
			.filter(|f| f.code == "LIC-UNKNOWN")
			.count(),
		4,
		"{subjects:?}"
	);
	assert!(subjects.contains(&"reactos/Web/Wallpaper/Dusk.bmp"));
	assert!(
		report
			.failures
			.iter()
			.any(|f| f.text.contains("2 components"))
	);
	// The good fixture carries those four overrides and passes.
	assert!(Fixture::named("good").run().failures.is_empty());
}

#[test]
fn upper_case_disc_names_are_still_covered() {
	let dir = tempfile::tempdir().unwrap();
	let report = run_in(dir.path(), "good", |fixture| {
		let tree = fixture.root.join("disc-tree.json");
		let text = fs::read_to_string(&tree)
			.unwrap()
			.replace("i386/txtsetup.sif", "I386/TXTSETUP.SIF");
		fs::write(&tree, text).unwrap();
		let cab = fixture.root.join("cab-tree.json");
		let text = fs::read_to_string(&cab)
			.unwrap()
			.replace("\"dir\": \"system32\"", "\"dir\": \"Elsewhere\"");
		fs::write(&cab, text).unwrap();
	});
	// Upper-case disc names are still covered; the cabinet's C:/ReactOS/** glob covers any directory.
	assert!(report.failures.is_empty(), "{:#?}", report.failures);
}

#[test]
fn a_cabinet_file_outside_every_glob_fails_lic_unknown() {
	let dir = tempfile::tempdir().unwrap();
	let report = run_in(dir.path(), "good", |fixture| {
		let path = fixture.package().join("inventory.json");
		let text = fs::read_to_string(&path)
			.unwrap()
			.replace("\"C:/ReactOS/**\"", "\"C:/ReactOS/system32/**\"");
		fs::write(&path, text).unwrap();
	});
	assert_eq!(
		codes(&report.failures),
		["LIC-UNKNOWN"],
		"{:#?}",
		report.failures
	);
	assert_eq!(report.failures[0].subject, "C:/ReactOS/explorer.exe");
}

#[test]
fn a_source_file_that_source_txt_names_and_the_package_lacks_fails_lic_source() {
	let dir = tempfile::tempdir().unwrap();
	let report = run_in(dir.path(), "good", |fixture| {
		fs::write(
			fixture.package().join("SOURCE.txt"),
			"Source pointers: ReactOS is in source/reactos-3f2a9c41.tar.\nThe Labs' written offer follows.\n",
		)
		.unwrap();
	});
	assert_eq!(
		codes(&report.failures),
		["LIC-SOURCE"],
		"{:#?}",
		report.failures
	);
	assert_eq!(report.failures[0].subject, "source/reactos-3f2a9c41.tar");
}

#[test]
fn a_changed_sum_or_an_unlisted_file_fails_lic_match() {
	let dir = tempfile::tempdir().unwrap();
	let fixture = Fixture::copied("good", dir.path());
	fs::write(
		fixture.package().join("WARNINGS.txt"),
		"changed after the sums\n",
	)
	.unwrap();
	fs::write(fixture.package().join("EXTRA.txt"), "never listed\n").unwrap();
	let report = fixture.run();
	assert_eq!(
		codes(&report.failures),
		["LIC-MATCH", "LIC-MATCH"],
		"{:#?}",
		report.failures
	);
	let subjects: Vec<&str> = report.failures.iter().map(|f| f.subject.as_str()).collect();
	assert!(subjects.contains(&"WARNINGS.txt") && subjects.contains(&"EXTRA.txt"));
}

#[test]
fn a_missing_sha256sums_fails_lic_match() {
	let dir = tempfile::tempdir().unwrap();
	let fixture = Fixture::copied("good", dir.path());
	fs::remove_file(fixture.package().join("SHA256SUMS")).unwrap();
	let report = fixture.run();
	assert_eq!(codes(&report.failures), ["LIC-MATCH"]);
	assert_eq!(report.failures[0].subject, "SHA256SUMS");
}

#[test]
fn a_wrapped_unofficial_sentence_still_counts_and_a_changed_one_does_not() {
	let dir = tempfile::tempdir().unwrap();
	let report = run_in(dir.path(), "good", |fixture| {
		let text = "Unofficial: it is not made, endorsed\r\nor supported by the ReactOS Project.\r\nThis is NOT LEGAL ADVICE.\r\n";
		fs::write(fixture.package().join("REMIX-README.txt"), text).unwrap();
		fs::write(fixture.root.join("disc-notices/REMIX-README.txt"), text).unwrap();
	});
	assert!(report.failures.is_empty(), "{:#?}", report.failures);
	let dir = tempfile::tempdir().unwrap();
	let report = run_in(dir.path(), "good", |fixture| {
		let text = "It is not made, endorsed or supported by ReactOS.\nNot legal advice.\n";
		fs::write(fixture.package().join("REMIX-README.txt"), text).unwrap();
		fs::write(fixture.root.join("disc-notices/REMIX-README.txt"), text).unwrap();
	});
	assert_eq!(codes(&report.failures), ["LIC-UNOFFICIAL"]);
}

#[test]
fn a_manifest_that_disagrees_with_the_files_fails_lic_packaged() {
	let dir = tempfile::tempdir().unwrap();
	let report = run_in(dir.path(), "good", |fixture| {
		fs::write(
			fixture.package().join("source/reactos-synthetic.tar"),
			"a different archive\n",
		)
		.unwrap();
		fs::write(
			fixture.package().join("source/stray.tar"),
			"not in the manifest\n",
		)
		.unwrap();
	});
	assert_eq!(
		codes(&report.failures),
		["LIC-PACKAGED", "LIC-PACKAGED", "LIC-PACKAGED"],
		"{:#?}",
		report.failures
	);
	let dir = tempfile::tempdir().unwrap();
	let report = run_in(dir.path(), "good", |fixture| {
		fs::remove_file(fixture.package().join("source/manifest.json")).unwrap();
	});
	assert!(
		report
			.failures
			.iter()
			.any(|f| f.code == "LIC-PACKAGED" && f.subject == "reactos")
	);
}

#[test]
fn a_tool_component_with_no_source_pointer_fails_lic_source() {
	let dir = tempfile::tempdir().unwrap();
	let report = run_in(dir.path(), "good", |fixture| {
		let path = fixture.package().join("inventory.json");
		let text = fs::read_to_string(&path)
			.unwrap()
			.replace("https://example.invalid/afterglow-themes", "");
		fs::write(&path, text).unwrap();
	});
	assert_eq!(
		codes(&report.failures),
		["LIC-SOURCE"],
		"{:#?}",
		report.failures
	);
	assert_eq!(report.failures[0].subject, "afterglow-themes");
}

#[test]
fn a_disc_notice_the_package_lacks_fails_lic_match() {
	let dir = tempfile::tempdir().unwrap();
	let report = run_in(dir.path(), "good", |fixture| {
		fs::write(
			fixture.root.join("disc-notices/LICENSES/EXTRA"),
			"only on the disc\n",
		)
		.unwrap();
	});
	assert_eq!(codes(&report.failures), ["LIC-MATCH"]);
	assert_eq!(report.failures[0].subject, "LICENSES/EXTRA");
}

#[test]
fn a_folder_that_is_not_a_package_is_told_apart() {
	let dir = tempfile::tempdir().unwrap();
	let facts = RecipeFacts::default();
	let input = PackageInput {
		package: dir.path(),
		disc_tree: None,
		cab_tree: None,
		disc_notices: None,
		facts: &facts,
	};
	assert!(remix_licence::try_check(&input).is_err());
	let report = remix_licence::check(&input);
	assert_eq!(codes(&report.failures), ["LIC-UNKNOWN"]);
	assert_eq!(report.failures[0].subject, "inventory.json");
}

#[test]
fn a_pe_naming_microsoft_warns_and_another_company_does_not() {
	let dir = tempfile::tempdir().unwrap();
	let microsoft = dir.path().join("a.bin");
	let other = dir.path().join("b.bin");
	let text = dir.path().join("c.bin");
	fs::write(&microsoft, tiny_pe("Microsoft Corporation")).unwrap();
	fs::write(&other, tiny_pe("Sunset Software")).unwrap();
	fs::write(&text, "MZ but not a PE").unwrap();
	assert_eq!(
		remix_licence::pe::company_name(&tiny_pe("Microsoft Corporation")).as_deref(),
		Some("Microsoft Corporation")
	);

	let mut facts = Fixture::named("good").facts;
	for (name, path) in [
		("files/Sunset/A.BIN", &microsoft),
		("files/Sunset/B.BIN", &other),
		("files/Sunset/C.BIN", &text),
	] {
		facts.user_files.push(UserFile {
			path: name.to_string(),
			component: Some("sunset-tools".to_string()),
			source: Some(path.clone()),
		});
	}
	let inventory = remix_licence::read_inventory(&Fixture::named("good").package()).unwrap();
	let found = remix_licence::warnings(&facts, &inventory);
	assert_eq!(codes(&found), ["WARN-MICROSOFT"], "{found:#?}");
	assert_eq!(found[0].subject, "files/Sunset/A.BIN");
}

#[test]
fn licence_expressions_and_refs_warn_only_when_unknown() {
	use remix_licence::{Distribution, UserComponent};
	let inventory = remix_licence::read_inventory(&Fixture::named("good").package()).unwrap();
	let case = |licence: &str, files: &[&str]| {
		let facts = RecipeFacts {
			distribution: Distribution::Private,
			user_components: vec![UserComponent {
				id: "x".to_string(),
				licence: Some(licence.to_string()),
				source_note: Some("here".to_string()),
				licence_files: files.iter().map(|f| f.to_string()).collect(),
			}],
			..RecipeFacts::default()
		};
		codes(&remix_licence::warnings(&facts, &inventory))
	};
	assert!(case("GPL-2.0-or-later WITH Classpath-exception-2.0", &[]).is_empty());
	assert!(case("Apache-2.0 OR MIT", &[]).is_empty());
	assert_eq!(case("LicenseRef-Mine", &[]), ["WARN-LICENCE-UNKNOWN"]);
	assert!(case("LicenseRef-Mine", &["LICENSE-Mine"]).is_empty());
	assert_eq!(
		case("See the file called LICENSE", &[]),
		["WARN-LICENCE-UNKNOWN"]
	);
	assert_eq!(case("AGPL-3.0-only", &[]), ["WARN-LICENCE-UNKNOWN"]);
	assert!(case("undeclared", &[]).is_empty());
}

#[test]
fn a_disc_listing_of_1300_files_checks_fast() {
	let dir = tempfile::tempdir().unwrap();
	let fixture = Fixture::copied("good", dir.path());
	let components: Vec<serde_json::Value> = (0..15)
		.map(|n| {
			serde_json::json!({
				"id": format!("c{n}"), "name": format!("Component {n}"), "origin": "reactos",
				"licence": "MIT", "licence_texts": ["LICENSE-MIT"], "source": "https://example.invalid/",
				"paths": [format!("dir{n}/**"), format!("C:/ReactOS/dir{n}/**")], "declared": true
			})
		})
		.collect();
	let inventory = serde_json::json!({"schema": 1, "from": "table", "components": components, "files": [], "undeclared": []});
	fs::write(
		fixture.package().join("inventory.json"),
		serde_json::to_vec(&inventory).unwrap(),
	)
	.unwrap();
	let files: Vec<serde_json::Value> = (0..1300)
		.map(|n| serde_json::json!({"path": format!("dir{}/sub{}/FILE{n}.DLL", n % 15, n % 7), "size": 1, "sha256": "00"}))
		.collect();
	fs::write(
		fixture.root.join("disc-tree.json"),
		serde_json::to_vec(&serde_json::json!({"schema": 1, "files": files})).unwrap(),
	)
	.unwrap();
	let cab: Vec<serde_json::Value> = (0..200)
		.map(|n| serde_json::json!({"name": format!("f{n}.dll"), "dir_id": 1, "dir": format!("dir{}", n % 15), "size": 1, "sha256": "00"}))
		.collect();
	fs::write(
		fixture.root.join("cab-tree.json"),
		serde_json::to_vec(
			&serde_json::json!({"schema": 1, "cabinet": "i386/reactos.cab", "sha256": "00", "files": cab}),
		)
		.unwrap(),
	)
	.unwrap();
	let started = std::time::Instant::now();
	let report = fixture.run();
	let elapsed = started.elapsed();
	eprintln!(
		"timing: checked 1300 disc files and 200 cabinet files against 15 components in {elapsed:?}"
	);
	assert!(
		report.failures.iter().all(|f| f.code != "LIC-UNKNOWN"),
		"{:#?}",
		&report.failures[..report.failures.len().min(3)]
	);
	assert!(elapsed.as_secs_f64() < 1.0, "{elapsed:?}");
}

#[test]
fn the_fixtures_copy_helper_keeps_bytes() {
	let dir = tempfile::tempdir().unwrap();
	copy_dir(&fixtures().join("good/package"), dir.path());
	assert_eq!(
		fs::read(dir.path().join("SHA256SUMS")).unwrap(),
		fs::read(fixtures().join("good/package/SHA256SUMS")).unwrap()
	);
}

/// Writes the evidence reports: `RMX_EVIDENCE_DIR=DIR cargo test -p remix-licence -- --ignored write_evidence`.
#[test]
#[ignore = "writes files for the evidence folder"]
fn write_evidence() {
	let Some(dir) = std::env::var_os("RMX_EVIDENCE_DIR") else {
		return;
	};
	let dir = std::path::PathBuf::from(dir);
	fs::create_dir_all(&dir).unwrap();
	for name in [
		"good",
		"fail-LIC-TEXT",
		"fail-LIC-UNKNOWN",
		"fail-LIC-MATCH",
		"warn-WARN-MICROSOFT",
	] {
		let json = serde_json::to_string_pretty(&Fixture::named(name).run()).unwrap() + "\n";
		fs::write(dir.join(format!("report-{name}.json")), json).unwrap();
	}
}
