mod common;

use std::path::{Path, PathBuf};

use plattenbau_core::source::TitleInput;

fn args(input: &TitleInput, with_i: bool) -> Vec<String> {
    input
        .input_args(with_i)
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

fn title(path: &Path, playlist: u32) -> TitleInput {
    TitleInput::BlurayTitle {
        path: path.to_path_buf(),
        playlist,
    }
}

#[test]
fn ffprobe_gets_playlist_before_url() {
    let a = args(&title(Path::new("E:\\"), 800), false);
    assert_eq!(a, vec!["-playlist", "800", "bluray:E:\\"]);
}

#[test]
fn ffmpeg_gets_i_before_url() {
    let a = args(&title(Path::new("E:\\"), 800), true);
    assert_eq!(a, vec!["-playlist", "800", "-i", "bluray:E:\\"]);
}

#[test]
fn iso_path_keeps_the_image_name() {
    let p = PathBuf::from("D:\\Filme\\Disc.iso");
    let a = args(&title(&p, 12), false);
    assert_eq!(a.last().unwrap(), "bluray:D:\\Filme\\Disc.iso");
}

#[test]
fn special_characters_survive() {
    let p = PathBuf::from("D:\\Meine Filme\\Disc & Co.iso");
    let a = args(&title(&p, 1), true);
    assert!(a.contains(&"bluray:D:\\Meine Filme\\Disc & Co.iso".to_string()));
}

#[test]
fn export_commands_prepend_the_app_folder_and_skip_dvdcss() {
    use plattenbau_core::encode::{self, Codec, Container, Deinterlace, EncoderChoice, Quality};
    use plattenbau_core::export::{ExportJob, remux_command, stage_command};
    use plattenbau_core::source::Title;

    let mut t = Title::empty(1, title(Path::new("E:\\"), 800));
    t.duration_secs = 300.0;
    let out = PathBuf::from("C:\\out\\film.mkv");
    let job = ExportJob {
        title: t.clone(),
        output: out.clone(),
        range: None,
    };
    let ff = Path::new("C:\\app\\ffmpeg.exe");
    let cmds = [
        remux_command(ff, &job.title, &job.output, None),
        stage_command(ff, &job.title, &job.output, None),
        encode::encode_command(
            ff,
            &job.title,
            &job.output,
            None,
            &encode::OutputProfile {
                codec: Codec::H265,
                container: Container::Mkv,
                quality: Quality::Medium,
                encoder: EncoderChoice::Cpu,
                deinterlace: Deinterlace::Auto,
                burn_forced: false,
            },
            "libx265",
        ),
    ];
    for cmd in cmds {
        let path = cmd
            .env
            .iter()
            .find(|(k, _)| k == "PATH")
            .map(|(_, v)| v.to_string_lossy().into_owned())
            .expect("PATH for libaacs");
        assert!(path.starts_with("C:\\app"), "{path}");
        assert!(
            cmd.env.iter().all(|(k, _)| k != "DVDCSS_METHOD"),
            "no DVD method on Blu-ray"
        );
    }
}

#[test]
fn dvd_and_file_inputs_keep_their_shape() {
    let dvd = TitleInput::DvdTitle {
        path: PathBuf::from("E:\\"),
        title: 3,
    };
    assert_eq!(
        args(&dvd, true),
        vec!["-f", "dvdvideo", "-title", "3", "-i", "E:\\"]
    );
    let file = TitleInput::File {
        path: PathBuf::from("C:\\a.mkv"),
    };
    assert_eq!(args(&file, false), vec!["C:\\a.mkv"]);
}
