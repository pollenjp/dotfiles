# ユーザーレベルの指示

この PC は Windows (Antigravity CLI `agy` は Windows のネイティブ実行ファイルとして動く)。`%USERPROFILE%\.gemini\` の `AGENTS.md`・
`config\skills\`・`config\rules\`・`config\hooks\`・`config\hooks.json` の `dotfiles-*` キー、および `antigravity-cli\settings.json` の
`statusLine` は、dotfiles の Windows の runner (`win/runner/`。PowerShell の `dotfiles apply`) が配ったもの。Nix (home-manager) と
`~/dotfiles/setup` は無い。

- 直接編集せず、repo の側を直して PR にする (ハブは repo を直さず子に任せる。子のマシンは作業で選び、Windows にある中身・Windows 向けの
  ファイル (`win/`・PowerShell など) はこの PC (`--on local`)、nix や bash の試験が要る作業は Linux)。merge の後、Windows の clone
  (`%USERPROFILE%\ghq\github.com\pollenjp\<repo>`) を pull して `dotfiles apply` で配り直す
- この `AGENTS.md` は組み立てた写し。直すのは dotfiles の `nix/files/agents/INSTRUCTIONS.md` (共通の部分) か `win/agy/AGENTS.windows.md`
  (この冒頭)。`config\skills\` と `config\rules\` は dotfiles と `agent-skills-private` (旧 `claude-skills`)・`agent-skills` の clone から Antigravity 向けにビルド出力した実体ファイルで、
  runner が写したファイルを変えると次の apply が衝突として知らせる
<!-- @host: privateSkills -->
- 話題ごとの skill は、skill の一覧に出ない (一覧には話題の入口 `pjp-pack-<話題>` が出る)。名前で指された `pjp-…` の skill が一覧に無ければ、
  `%USERPROFILE%\.gemini\config\skills\<名前>\SKILL.md` を読んで従う
<!-- @end -->
- hook と status line は、runner が写した `config\hooks\dotfiles-agy.exe` が動かす (どの hook を入れたかは dotfiles の `win/README.md` の
  「Antigravity (agy)」の `agy-hooks`)
- `a` / `agy-git` 経由で起動した Antigravity の git は、ラッパーの `GIT_CONFIG_*` と `GCM_INTERACTIVE=never` で commit・tag を無署名にし、
  GitHub へは gh の資格情報 (HTTPS) で通す (1Password の SSH の鍵を使わない)。GitHub の操作は gh で打つ
- Git Bash には時刻帯のデータ (zoneinfo) が無く、`TZ=Asia/Tokyo date` は誤りを出さずに UTC (GMT) を返す。Git Bash で日本時間を出すときは
  POSIX の形の `TZ=JST-9` を付けるか (`TZ=JST-9 date +%Y%m%d%H%M`)、PowerShell の `Get-Date` を使う
<!-- @host: onePassword -->
- SSH の中継を使うホストの op-reason の hook は、ssh の見える git (`git fetch`・`git push` など) を、行き先が HTTPS だけと分からなければ理由が無いと止める。
  止められたら、何のために・どこへを 1 文の理由にして `OPREASON_SSH_REASON` に付けて打ち直す (HTTPS なら窓は出ない)
<!-- @end -->
