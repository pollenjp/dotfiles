# ユーザーレベルの指示

この PC は Windows (Claude Code は Windows のアプリで、Bash の tool は Git Bash で動く)。`%USERPROFILE%\.claude\` の `CLAUDE.md`・
`skills/`・`agents/`・`commands/`・`rules/`・`hooks/` と `settings.json` の一部 (hook・status line・skill の見え方・env) は、dotfiles の
Windows の runner (`win/runner/`。PowerShell の `dotfiles apply`) が配ったもの。Nix (home-manager) と `~/dotfiles/setup` は無い。

- 直接編集せず、repo の側を直して PR にする (ハブは repo を直さず子に任せる。子のマシンは作業で選び、Windows にある中身・Windows 向けの
  ファイル (`win/`・PowerShell など) はこの PC (`--on local`)、nix や bash の試験が要る作業は Linux)。merge の後、Windows の clone
  (`%USERPROFILE%\ghq\github.com\pollenjp\<repo>`) を pull して `dotfiles apply` で配り直す
- この `CLAUDE.md` は組み立てた写し。直すのは dotfiles の `nix/files/agents/INSTRUCTIONS.md` (共通の部分) か `win/claude-code/CLAUDE.windows.md`
  (この冒頭)。`skills/` と `rules/` は dotfiles と `agent-skills-private` (旧 `claude-skills`)・`agent-skills` の clone から Claude 向けにビルド出力した実体ファイル
  (plugin を兼ねる skill のみ junction) で、runner が写したファイルを変えると次の apply が衝突として知らせる
- hook と status line は、runner が写した `hooks\dotfiles-claude.exe` が動かす。入れたのは Linux の hook の一部だけ (下の節が名指す
  `~/.claude/hooks/*.sh` は Linux の形。どれを入れたかは dotfiles の `win/README.md` の「Claude Code の設定」)
- Claude の会話の git は、settings.json の env で commit・tag を無署名にし、GitHub へは gh の資格情報 (HTTPS) で通す (1Password の SSH の
  鍵を使わない)。GitHub の操作は gh で打つ
- Git Bash には時刻帯のデータ (zoneinfo) が無く、`TZ=Asia/Tokyo date` は誤りを出さずに UTC (GMT) を返す。Git Bash で日本時間を出すときは
  POSIX の形の `TZ=JST-9` を付けるか (`TZ=JST-9 date +%Y%m%d%H%M`)、PowerShell の `Get-Date` を使う
<!-- @host: onePassword -->
- SSH の中継を使うホストの op-reason の hook は、ssh の見える git (`git fetch`・`git push` など) を相手が HTTPS でも理由が無ければ止める。
  止められたら、何のために・どこへを 1 文の理由にして `OPREASON_SSH_REASON` に付けて打ち直す (GitHub は HTTPS で通るので、窓は出ない)
<!-- @end -->
