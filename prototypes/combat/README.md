# 戦闘試作

狩人1人・武器1種・魔物1体の戦闘を段階的に作ります。現在は最初の3D起動確認用です。床・2m間隔の目盛り・照明・カメラ・狩人と魔物の仮形状を表示します。移動・衝突・戦闘はまだありません。

Rust 1.100.1（`rust-toolchain.toml`）とBevy 0.20.1を使用します。依存の解決結果は`Cargo.lock`で共有します。

## 起動

```bash
cd prototypes/combat
cargo run --locked
```

初回はツールチェーンと依存の取得に通信が必要です。Linuxでは描画可能なデスクトップセッションとGPUドライバー、およびBevyの[OS依存パッケージ](https://bevy.org/learn/quick-start/getting-started/setup/)が必要です。初回コンパイルには時間がかかります。

Escまたはウィンドウの閉じるボタンで終了します。

## 確認

```bash
cargo fmt --check
cargo clippy --locked -- -D warnings
cargo run --locked -- --smoke-test
```

`--smoke-test` は実際にウィンドウと3D画面を起動し、180フレーム後に一時ディレクトリへ`karigane-combat-smoke.png`を保存して正常終了します。通常起動と同じくデスクトップとGPUが必要です。

## 起動確認済みの画面

![床・狩人と魔物の仮形状](../../docs/images/combat-startup.png)

## 開発の区切り

`feat/combat-prototype`で作業し、起動確認などの動く区切りで`main`へ取り込みます。作業リストと完了条件は机「狩鐘（かりがね）」の「Bevy試作」を参照してください。
