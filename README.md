# try-rust-karaoke
通常の音楽ファイルをボーカルOFFの音楽ファイルに変換する試み

## setup command

```bash
% touch .mise.toml
% printf "\n[tools]\nrust = \"1.91.1\"\n" >> .mise.toml
% mise trust
% mise install

% cargo new karaoke-rs
% cargo add symphonia --features "all" # 全コーデックをインストール
% cargo add hound
```

## about karaoke-rs01

センターキャンセルでインストを生成する
