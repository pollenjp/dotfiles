module review-skill/scripts

// 使う機能の下限だけを書く。新しいパッチ版を書くと、それより古い Go の PC (Windows の mise の go・nixpkgs の go など) で、hook が
// 動くたびに Go が toolchain を落としに行く。検査と build に使う版は repo の root の mise.toml が決める
go 1.27.0

tool (
	review-skill/scripts/cmd/check_ifchange
	review-skill/scripts/cmd/pr_gate
)
