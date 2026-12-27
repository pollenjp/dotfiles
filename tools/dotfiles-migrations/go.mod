module dotfiles-migrations

// 使う機能 (tool ディレクティブ) の下限だけを書く。新しい版を書くと、それより古い Go の PC で実行のたびに toolchain を取りに行く。検査に使う版は .github/mise.toml が決める
go 1.24.0

tool (
	dotfiles-migrations/cmd/dotfiles-migrations
)
