# dotfiles の Semantic Versioning の版番号。
# リポジトリ直下の VERSION と常に一致させる (.github/workflows/nix.yml の lint ジョブで検証)。
# nix/ サブディレクトリが flake root (path:./nix) のため、pure eval で ../VERSION を直接読めないためここに持つ。
"1.24.0"
