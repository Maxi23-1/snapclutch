//! Not a test but a measurement: encodes the same pictures in every way and leaves the files for FFmpeg to judge.

use super::*;
use crate::windows::{
    d3d::adapters,
    system::{now, Com},
};
use nvenc::{Nvenc, Tuning};
use std::{fs::File, io::Read, io::Write, path::PathBuf};
use transform::Transform;

const SIZE: (u32, u32) = (1920, 1080);

fn encode(
    device: &Device,
    name: &str,
    encoder: Result<Box<dyn Encoder>, CaptureError>,
    folder: &std::path::Path,
) {
    let mut encoder = match encoder {
        Ok(encoder) => encoder,
        Err(error) => return println!("{name}: {error}"),
    };
    let mut input = File::open(folder.join("input.nv12")).unwrap();
    let mut output = File::create(folder.join(name)).unwrap();
    output.write_all(&encoder.headers()).unwrap();
    let mut picture = vec![0; (SIZE.0 * SIZE.1 * 3 / 2) as usize];
    let surfaces = encoder.surfaces();
    let (mut sent, mut done, mut busy) = (0, 0, 0);
    let mut write = |picture: Encoded| {
        output.write_all(picture.data).unwrap();
        done += 1;
    };
    while input.read_exact(&mut picture).is_ok() {
        let since = now();
        let surface = loop {
            assert!(now() - since < 3_000_000_000, "{name} is stuck");
            encoder.collect(&mut write).unwrap();
            if let Some(surface) = encoder.free() {
                break surface;
            }
            if let Some(pending) = encoder.pending() {
                wait(&[pending], 100);
            }
        };
        let resource: windows::Win32::Graphics::Direct3D11::ID3D11Resource =
            windows::core::Interface::cast(&surfaces[surface]).unwrap();
        unsafe {
            device.context.UpdateSubresource(
                &resource,
                0,
                None,
                picture.as_ptr().cast(),
                SIZE.0,
                0,
            );
        }
        let since = now();
        let key = sent % 60 == 0;
        encoder
            .submit(surface, sent as Time * 16_666_667, key)
            .unwrap();
        busy += now() - since;
        sent += 1;
    }
    for _ in 0..20 {
        if let Some(pending) = encoder.pending() {
            wait(&[pending], 50);
        }
        encoder.collect(&mut write).unwrap();
    }
    println!(
        "{name}: {sent} sent, {done} done, {:.0} microseconds in each call",
        busy as f64 / sent as f64 / 1000.0
    );
}

#[test]
#[ignore = "needs an NVIDIA card and input.nv12 in the folder that SNAPCLUTCH_COMPARE names"]
fn compare() {
    let folder = PathBuf::from(std::env::var("SNAPCLUTCH_COMPARE").unwrap());
    let bitrate = std::env::var("SNAPCLUTCH_BITRATE").map_or(20_000, |text| text.parse().unwrap());
    let _com = Com::new();
    let adapter = adapters().unwrap().remove(0);
    let device = Device::new(&adapter).unwrap();
    for codec in [Codec::H264, Codec::Hevc] {
        let settings = Settings {
            codec,
            width: SIZE.0,
            height: SIZE.1,
            fps: 60,
            bitrate,
        };
        let end = if codec == Codec::H264 { "h264" } else { "hevc" };
        for (name, preset, b_frames, two_pass, adaptive) in [
            ("p1", 1, 0, false, true),
            ("p4", 4, 0, false, true),
            ("p4-plain", 4, 0, false, false),
            ("p4-two", 4, 0, true, true),
            ("p4-b2", 4, 2, false, true),
            ("p5", 5, 0, false, true),
            ("p6", 6, 0, false, true),
            ("p7", 7, 0, false, true),
        ] {
            let tuning = Tuning {
                preset,
                b_frames,
                two_pass,
                adaptive,
            };
            let encoder = Nvenc::new(&device, settings, tuning)
                .map(|encoder| Box::new(encoder) as Box<dyn Encoder>);
            encode(&device, &format!("{name}.{end}"), encoder, &folder);
        }
        let encoder = Transform::hardware(&device, settings)
            .map(|encoder| Box::new(encoder) as Box<dyn Encoder>);
        encode(&device, &format!("transform.{end}"), encoder, &folder);
    }
}
