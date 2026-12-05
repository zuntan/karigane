# 狩鐘 — Karigane

初期の『モンスターハンター』を参照する、シンプルなハンティングアクションの企画・試作プロジェクトです。具体的なキャラクター・造形・音・文章などは独自に制作します。

当面はLinux上でRust／Bevyを使い、AI主体で制作します。最初の目標は、一体の魔物との間合い・攻撃・回避・弱点狙いに手応えを出すことです。初期モデルは仮のものとし、制作が進んだら造形・骨格・アニメーションを磨きます。

現在は移動・カメラの試作まで完了し、ユーザーの操作確認も済んでいます。Rust 1.100.1／Bevy 0.20.1で、歩き・駆け足・追従視点・床と境界の制約・初期位置への復帰を用意し、9件の自動テストと実GPUでの描画を確認しました。戦闘はこれからです。机の「Bevy試作」に、6段階の作業リストと完了条件を定義しています。

- 開発名：狩鐘（かりがね）
- リポジトリ：[zuntan/karigane](https://github.com/zuntan/karigane)
- ディレクトリ名：`karigane`（変更済み）
- 企画の記録：Tabletopの机「狩鐘（かりがね）」
- 再開手順と環境調査：[docs/development-handoff.md](docs/development-handoff.md)

## 試作の開発

戦闘試作は [`prototypes/combat/`](prototypes/combat/README.md) に配置し、`feat/combat-prototype` ブランチで開発します。起動確認などの動く区切りで `main` に取り込みます。試作を本体へ育てるか作り直すかは、戦闘の手応えを確認してから判断します。

```bash
cd prototypes/combat
cargo run --locked
```

WASDで移動、Shiftで駆け足、右ドラッグまたは矢印キーで視点変更、ホイールでズーム、Rで復帰、Escで終了します。初回は依存取得とビルドが必要です。
