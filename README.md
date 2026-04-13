# famiemu-sample

**famiemu-sample** は、Rust + WebAssembly で動作するファミコン（NES）エミュレータのサンプルプログラム集です。エミュレータの仕組みや NES ROM の作り方を学ぶための学習用リポジトリとして公開しています。

このリポジトリは 2 つの構成を含みます。

- ルート: `mini` ベースの簡易版
- `full/`: フルバージョン

## 前提

- Rust toolchain
- `wasm-pack`
- ローカル HTTP サーバー
  - 例: `python3 -m http.server`

## mini をビルドして起動する

リポジトリルートで実行します。

```bash
wasm-pack build --target web --out-dir web/pkg
cd web
python3 -m http.server 8000
```

ブラウザで `http://localhost:8000` を開きます。

## フルバージョンをビルドして起動する

`full/` で実行します。

```bash
cd full
wasm-pack build --target web --out-dir web/pkg
cd web
python3 -m http.server 8000
```

ブラウザで `http://localhost:8000` を開きます。

## デモ ROM

`demo/` ディレクトリにエミュレータ上で動作する簡単な NES ROM サンプルが含まれています。

| サンプル | 内容 |
|----------|------|
| `demo/joypad/joypad.nes` | ジョイパッド入力を読み取り、矢印キーでスプライトを上下左右に動かす最小サンプル |
| `demo/scale/scale.nes` | Pulse 1 でドレミファソラシドの音階をループ再生する音声サンプル |

### 解説記事（Zenn）

`demo/` の ROM がどう動いているか、機械語とエミュレータ（Rust）の実装を対応させながら補足した記事です。

- [割り込みの隙間に、スプライトは動いていた](https://zenn.dev/uchiko/articles/bafc04e5b4e24b) — `joypad` サンプル（リセットベクタ〜初期化、VBlank 待ち、パレット・OAM DMA、NMI でのジョイパッド読み取りとスプライト移動）
- [あの音の正体―ファミコンが奏でるドレミの仕組み](https://zenn.dev/uchiko/articles/b1c7e77c1840d3) — `scale` サンプル（APU Pulse 1、タイマーと周波数、NMI での音程切り替えと音符テーブル）

いずれも `mini` の Web UI（`http://localhost:8000`）で NES ファイルを読み込むとそのまま実行できます。

ROM を再ビルドする場合はリポジトリルートで次を実行します。

```bash
python3 demo/build.py joypad   # demo/joypad/joypad.nes を生成
python3 demo/build.py scale    # demo/scale/scale.nes を生成
```

## フルバージョンの CLI ツール

`full/` にはフルバージョン用のデバッグバイナリがあります。

```bash
cd full
cargo run --bin apu_diag -- path/to/rom.nes
cargo run --bin frame_dump -- path/to/rom.nes
cargo run --bin blargg_runner -- path/to/test.nes
```
