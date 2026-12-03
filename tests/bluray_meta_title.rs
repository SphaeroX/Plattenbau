//! Task_41: the Blu-ray title from `BDMV/META/DL/bdmt_*.xml` is a better
//! search term than a volume label like `AVENGERS_BD`.

mod common;

use plattenbau_core::bluray::meta_title;

const XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<disclib xmlns="urn:BDA:bdmv;disclib">
  <di:discinfo xmlns:di="urn:BDA:bdmv;discinfo">
    <di:title>
      <di:name>Marvel's The Avengers - Blu-ray&#8482;</di:name>
    </di:title>
  </di:discinfo>
</disclib>"#;

fn meta(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let d = common::fake_bluray_dir(name, false);
    let dl = d.join("BDMV/META/DL");
    std::fs::create_dir_all(&dl).unwrap();
    for (f, text) in files {
        std::fs::write(dl.join(f), text).unwrap();
    }
    d
}

#[test]
fn titel_aus_den_disc_metadaten_ohne_formatzusatz() {
    let d = meta("bd-meta-eng", &[("bdmt_eng.xml", XML)]);
    assert_eq!(meta_title(&d).as_deref(), Some("Marvel's The Avengers"));
    let real = XML.replace("&#8482;", "™");
    let d = meta("bd-meta-tm", &[("bdmt_eng.xml", &real)]);
    assert_eq!(meta_title(&d).as_deref(), Some("Marvel's The Avengers"));
}

#[test]
fn deutsch_vor_englisch_und_entities() {
    let ger = XML.replace(
        "Marvel's The Avengers - Blu-ray&#8482;",
        "Die R&#228;cher &amp; Co. (Blu-ray)",
    );
    let d = meta(
        "bd-meta-ger",
        &[("bdmt_eng.xml", XML), ("bdmt_ger.xml", &ger)],
    );
    assert_eq!(meta_title(&d).as_deref(), Some("Die Rächer & Co."));
}

#[test]
fn ohne_metadaten_oder_mit_leerem_namen_nichts() {
    let d = common::fake_bluray_dir("bd-meta-none", false);
    assert_eq!(meta_title(&d), None);
    let d = meta(
        "bd-meta-empty",
        &[("bdmt_eng.xml", "<di:name>  </di:name>")],
    );
    assert_eq!(meta_title(&d), None);
}

struct Ok300;

impl plattenbau_core::process::ProcessRunner for Ok300 {
    fn run(
        &self,
        _: &plattenbau_core::process::CommandSpec,
    ) -> Result<plattenbau_core::process::ProcessOutput, plattenbau_core::process::ProcessError>
    {
        Ok(plattenbau_core::process::ProcessOutput {
            exit_code: Some(0),
            stdout: r#"{"streams":[],"format":{"duration":"300.0"},"chapters":[]}"#.into(),
            ..Default::default()
        })
    }
    fn spawn(
        &self,
        _: &plattenbau_core::process::CommandSpec,
        _: plattenbau_core::process::LineSink,
        _: plattenbau_core::process::CancelToken,
    ) -> Result<plattenbau_core::process::ProcessOutput, plattenbau_core::process::ProcessError>
    {
        unreachable!()
    }
}

#[test]
fn analyse_traegt_den_metadatentitel() {
    let d = meta("bd-meta-analysis", &[("bdmt_eng.xml", XML)]);
    let pl = d.join("BDMV/PLAYLIST");
    std::fs::create_dir_all(&pl).unwrap();
    std::fs::write(pl.join("00800.mpls"), common::mpls_blob(300, &[])).unwrap();
    let a = plattenbau_core::source::analyze_source(
        &Ok300,
        std::path::Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &plattenbau_core::process::CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.meta_title.as_deref(), Some("Marvel's The Avengers"));
}
