# ユーザーレベルの指示

この PC は Windows で、Bash の tool は Git Bash で動く (Nix (home-manager) と `~/dotfiles/setup` は無い)。`%USERPROFILE%\.claude\` の
`CLAUDE.md`・`skills/`・`agents/`・`commands/`・`rules/`・`hooks/` と `settings.json` の一部 (hook・status line・skill の見え方・env) は、dotfiles の
Windows の runner (`win/runner/`。PowerShell の `dotfiles apply`) が配った写し。

- 直接編集せず (変えると次の apply が衝突として知らせる)、元の repo を直して PR にする。merge の後、Windows の clone
  (`%USERPROFILE%\ghq\github.com\pollenjp\<repo>`) を pull して `dotfiles apply` で配り直す
- この `CLAUDE.md` の元は dotfiles の `nix/files/agents/INSTRUCTIONS.md` (共通の部分) と `win/claude-code/CLAUDE.windows.md` (この冒頭)、
  `skills/` と `rules/` の元は dotfiles・`agent-skills-private` (旧 `claude-skills`)・`agent-skills`
- ハブの会話は、repo を直さず子に任せる。Windows にある中身・Windows 向けのファイル (`win/`・PowerShell など) はこの PC の子 (`--on local`)、
  nix や bash の試験が要る作業は Linux の子にする
- hook と status line は `hooks\dotfiles-claude.exe` が動かす。入れたのは Linux の hook の一部だけ (dotfiles の `win/README.md` の
  「Claude Code の設定」)
- Claude の会話の git は、commit・tag を無署名にし、GitHub へは gh の資格情報 (HTTPS) で通す設定になっている (1Password の SSH の鍵を
  使わない)。GitHub の操作は gh で打つ
- Git Bash には時刻帯のデータが無く、`TZ=Asia/Tokyo date` は誤りを出さずに UTC を返す。日本時間は `TZ=JST-9 date +%Y%m%d%H%M` のように `TZ=JST-9` を付けるか、
  PowerShell の `Get-Date` で出す
<!-- @host: onePassword -->
- SSH の中継を使うホストの op-reason の hook は、ssh の見える git (`git fetch`・`git push` など) を、行き先が HTTPS だけと分からなければ理由が無いと止める。
  止められたら、何のために・どこへを 1 文の理由にして `OPREASON_SSH_REASON` に付けて打ち直す (HTTPS なら窓は出ない)
<!-- @end -->
