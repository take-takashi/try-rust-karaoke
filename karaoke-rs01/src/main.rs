use std::env;
use std::error::Error;
use std::fs::File;
use std::path::Path;

use hound::{SampleFormat, WavSpec, WavWriter};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();

    if args.len() < 3 {
        eprintln!("使い方: {} <input.m4a> <output.wav> [mid_gain]", args[0]);
        eprintln!("例: {} song.m4a song_karaoke.wav 0.2", args[0]);
        std::process::exit(1);
    }

    let input_path = &args[1];
    let output_path = &args[2];

    let mid_gain: f32 = if args.len() >= 4 {
        args[3].parse().unwrap_or(0.2)
    } else {
        0.2
    };

    make_karaoke(input_path, output_path, mid_gain)?;

    println!(
        "完成: {} -> {} (mid_gain = {})",
        input_path, output_path, mid_gain
    );

    Ok(())
}

/// m4a を読み込み、センター成分（ボーカル想定）を弱めた WAV を出力する
fn make_karaoke(input: &str, output: &str, mid_gain: f32) -> Result<(), Box<dyn Error>> {
    // ファイルオープン
    let file = File::open(input)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    // 拡張子ヒント（必須ではないが精度向上）
    let mut hint = Hint::new();
    if let Some(ext) = Path::new(input).extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    } else {
        hint.with_extension("m4a");
    }

    // フォーマットのプローブ
    let probed = symphonia::default::get_probe().format(
        &hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    )?;
    let mut format = probed.format;

    // デフォルトトラック（通常はオーディオトラック）を取得
    let (track_id, codec_params) = {
        let track = format
            .default_track()
            .ok_or("デフォルトのオーディオトラックが見つかりません")?;
        (track.id, track.codec_params.clone())
    };

    // デコーダを作成
    let dec_opts = DecoderOptions::default();
    let mut decoder = symphonia::default::get_codecs().make(&codec_params, &dec_opts)?;

    // サンプルレートとチャンネル数
    let sample_rate = codec_params.sample_rate.ok_or("サンプルレートが不明です")?;
    let channels = codec_params.channels.ok_or("チャンネル情報が不明です")?;
    let channel_count = channels.count();

    if channel_count != 2 {
        return Err("このサンプルはステレオ専用です（channels != 2）".into());
    }

    // WAV 出力の準備（16bit ステレオ）
    let spec = WavSpec {
        channels: 2,
        sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(output, spec)?;

    // 一時バッファ
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    // パケットループ
    loop {
        // 次のパケットを取得
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break;
            }
            Err(e) => return Err(Box::new(e)),
        };

        // 目的のトラック以外はスキップ
        if packet.track_id() != track_id {
            continue;
        }

        // パケットをデコード
        let decoded = decoder.decode(&packet)?;

        // SampleBuffer を初期化（最初の1回）
        if sample_buf.is_none() {
            sample_buf = Some(SampleBuffer::<f32>::new(
                decoded.capacity() as u64,
                *decoded.spec(),
            ));
        }

        let buf = sample_buf.as_mut().unwrap();
        buf.copy_interleaved_ref(decoded);

        // buf.samples() はインターリーブされた f32 PCM: [L, R, L, R, ...]
        let samples = buf.samples();

        // センターキャンセル処理しながら書き込む
        let max_val = i16::MAX as f32;

        for frame in samples.chunks_exact(2) {
            let l = frame[0];
            let r = frame[1];

            // Mid/Side
            let mid = (l + r) * 0.5;
            let side = (l - r) * 0.5;

            let new_mid = mid * mid_gain;

            let mut new_l = new_mid + side;
            let mut new_r = new_mid - side;

            // クリッピング
            new_l = new_l.clamp(-1.0, 1.0);
            new_r = new_r.clamp(-1.0, 1.0);

            let il = (new_l * max_val) as i16;
            let ir = (new_r * max_val) as i16;

            writer.write_sample(il)?;
            writer.write_sample(ir)?;
        }
    }

    writer.finalize()?;
    Ok(())
}
