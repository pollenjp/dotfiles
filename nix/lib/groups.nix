# 設定グループ (道具の集合) と、道具の表 (dotfiles-private の docs/adr/109_host_groups_minimum_all_*・docs/adr/168_win_cua_driver_mcp_*。前の段の組は ADR 057)。
#
# ホストは設定グループを 1 つ選び (dotfiles.group。mkHome の group)、グループに入る道具は全部既定で on、入らない道具は既定で off に
# なる。グループはカテゴリのラベルでなく、道具の集合。3 つで、minimum ⊂ almost ⊂ all:
#
#   minimum   どの PC にも初めからあってほしいもの。switch の無い基本の道具 (下の base。常に入る) と、minimum = true の道具の switch
#             (証明書の束・掃除)。グループを書かないホストもこれ。ほとんどのホストは minimum にして、使う道具をホストのファイルで足す
#   almost    all から all だけの Windows 道具 (windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval・windowsVsCode) を除いたもの (Linux の道具は all と同じ、Windows は allOnly の道具だけ既定で off)
#   all       道具を全部 (minimum・almost の全部と、allOnly = true の道具を含むほかの道具の switch の全部)
#
# 道具の既定は「グループに入る && そのマシンで効く」。効くかは 2 つで決まる:
#
#   env       環境の条件 (下の envs の名前)。そのマシンの事実 (WSL か・Linux か) で、グループでは決めない。合わなければ
#             グループに入っていても既定で off にする (評価で止めない。assertion は、ホストが素の値で書いた誤りのためにだけ残る)
#   requires  効く条件。ほかの道具の switch (option の path)。どれかが false なら値によらず効かない (既定も off)
#
# ここは表 (data) だけを持つ。option の既定は home/options.nix に素の式で書く (`builtins.elem config.dotfiles.group [ "almost" "all" ] && <env> && <requires>`。
# options.nix を読めば既定が分かり、dotfiles-private の hostmap の読み手もたどれる形。ADR 057 §4 で表から既定を作る形を退けたわけと同じ)。
# 表と既定が合っていることは tests/groups.nix (flake の checks の groups-state) が、環境の組 4 つと 3 つのグループで確かめる。
# 道具の switch を足すときは、ここと options.nix の両方を直し、minimum・almost に入れるかを決める (all には必ず入る)。
#
# 表を読むもの: home/modules/group.nix (~/.local/state/dotfiles/group.json。setup が読んで手順を飛ばす)・lib/host-summary/ (ホストの
# 要約と nix/groups.md)・flake.nix の lib.windowsGroups (win/runner/groups.json)・tests/groups.nix・tests/group-minimum.nix。
#
#   groups         グループ。並びは既定の minimum から
#   removedGroups  やめたグループの名前 (ADR 057 の 3 つ) → 前のグループと同じ道具にするために足す道具の説明。書いたホストは評価で止める
#   envs           環境の条件の名前 → 要約と nix/groups.md に出す名前 (label)・何で決まるか (doc)・合わないときの文 (off)
#   base           switch の無い基本の道具 (常に入る。minimum の中)。要約の図と nix/groups.md に出すだけ
#   tools          道具の switch。並びは前の表 (ADR 057) の順 (段の印は出さない)
#     key       group.json の tools のキーと、setup が読む bootstrap の見出し (# tool: <key>) の名前
#     option    dotfiles からの path (bool の option)
#     minimum   minimum に入るか (all には必ず入る)
#     env       環境の条件 (envs の名前)
#     requires  効く条件 (ほかの道具の option の path)
#     follows   既定がグループでなく、ほかの道具 (key) の値に従う (linger は herdrCore に従う。ADR 101)。従う先の値が既定になる
#     short     ホストの要約の図の箱に出す短い名前 (下の shorts。無ければ label)
#     runner    Windows の runner (win/runner/) が手順の gate で読む道具か (下の runnerTools)
#     runnerRequires  Windows の runner の側だけの依存 (runner の道具の key → わけ)。この道具が on なのに、ここに並べた道具が off なら、runner は
#               ホストの値を読むときに止める (終了コード 2)。Nix の requires (option の既定を決める) とは別に持つ: Windows の runner だけが
#               意味を持たせる道具があり (herdrHub は Windows の herdr-app のハブで、Linux では何もしない)、Linux の既定を変えないため
#     runnerRequiresAny  Windows の runner の側だけの「いずれか 1 つ以上が on」の依存 ([ { tools = [ ... ]; why = "..."; } ])。この道具が on なのに、
#               tools のすべてが off なら、runner はホストの値を読むときに止める (終了コード 2)。3 agent 横断 (Claude Code・Antigravity・Codex) 用
#   runnerOnlyTools  Windows の runner だけが読む道具 (Nix の option が無く、group.json にも入らない。Windows のアプリと設定の windowsXxx・pjpPrivateRepos・windowsGh。下の runnerOnlyTools)
#   runnerDeps     runner の止める条件の表 (runner の道具の key → 要る道具の key → わけ)。runnerRequires と runnerOnlyTools の requiredBy を
#                  合わせたもの。flake の lib.windowsGroups (groups.json の requires・requiresWhy) と lib/host-summary/ が読む
#   runnerDepsAny  runner の「いずれか 1 つ以上が on」の止める条件の表 (runner の道具の key → [ { tools; why; } ])。
#                  flake の lib.windowsGroups (groups.json の requiresAny) と lib/host-summary/ が読む
#   skills         skill の依存 (skill の名前 → OS ごとに要る道具の key。下の skills)
let
  groups = [
    {
      name = "minimum";
      label = "最低限";
      description = "どの PC にも初めからあってほしいもの (基本の道具と、証明書の束・掃除)。ほとんどのホストはこれにして、使う道具をホストのファイルで足す (グループを書かないホストもこれ)";
    }
    {
      name = "almost";
      label = "ほぼ全部";
      description = "all から all だけの Windows 道具 (windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval・windowsVsCode) を除いたもの (Linux の道具は all と同じ、Windows はこれらだけ既定で off)。これらを入れずに他の全部を揃えたい PC で選ぶ";
    }
    {
      name = "all";
      label = "全部";
      description = "道具を全部入れる (minimum・almost の全部と、windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval・windowsVsCode を含むほかの道具の switch の全部)。環境が合わない道具 (WSL だけ・Linux だけなど) は、そのマシンでは入らない。道具の前提 (1Password の署名の鍵・Windows の側の SSH の中継・Notion の宛先など) もそろう PC で選ぶ (README の「設定グループ」)";
    }
  ];

  groupNames = map (g: g.name) groups;

  # 前のグループ (ADR 057) と同じ道具にするために足す道具。書き方は nix/README.md の「設定グループ」の「前のグループから移す」
  removedGroups = {
    personal = "前の personal と同じにするなら Claude Code・herdr-core・claude-skills・cc-pages・ntn・git の名前とメール (Windows は runner のホストの値の [tools] で Windows の Claude Code・herdr-app・claude アカウント・Claude Desktop・ntn も)";
    company = "前の company と同じにするなら Claude Code・herdr-core (Windows は runner のホストの値の [tools] で Windows の Claude Code・herdr-app も) と、ホストで足していた道具";
    client = "前の client と同じにするなら、ホストで足していた道具だけ";
  };

  envs = {
    linux = {
      label = "Linux";
      doc = "Linux (macOS でない)";
      off = "Linux でない";
    };
    wsl = {
      label = "WSL";
      doc = "`wsl.enable`";
      off = "WSL でない";
    };
    windowsUser = {
      label = "Windows のユーザー名がある (WSL)";
      doc = "WSL なら `wsl.onePassword.windowsUserName` (既定は `wsl.windowsUserName`) が null でない (WSL でなければいつも)";
      off = "Windows のユーザー名が無い";
    };
  };

  # Windows のアプリと設定の道具 (runnerOnlyTools の行)。Windows の runner の手順が読む
  winTool =
    key: label: extra:
    {
      inherit key label;
      short = shorts.${key} or label;
      minimum = false;
      allOnly = false;
      windows = true;
      requires = [ ];
      requiredBy = { };
    }
    // extra;

  tool =
    key: label: option: extra:
    {
      inherit key label option;
      minimum = false;
      env = [ ];
      requires = [ ];
      follows = null;
      short = shorts.${key} or label;
      runner = builtins.elem key runnerTools;
      runnerRequires = { };
      runnerRequiresAny = [ ];
    }
    // extra;

  # ホストの要約の図 (lib/host-summary/ の HTML) の箱に出す短い名前。箱の幅に収まる長さにし、label (表とポップアップに出す) と
  # 同じ道具だと分かる名前にする
  shorts = {
    windowsTypeClipboard = "Win の type-clipboard";
    windowsCcPages = "Win の cc-pages";
    exeExecTrace = ".exe の起動の記録";
    mtuGuard = "MTU の見張り";
    osCaBundle = "証明書の束 (OS)";
    cleanup = "store・mise の掃除";
    claude = "Claude Code";
    herdrCore = "herdr-core (hc)";
    herdrApp = "herdr-app";
    linger = "systemd の linger";
    windowsClaudeCode = "Win の Claude Code";
    windowsHerdr = "Win の herdr-app";
    t3Code = "T3 Code";
    windowsT3Code = "Win の T3 Code";
    privateSkills = "private な skill";
    herdrHub = "集約ハブ ~/h";
    windowsClaudeAccounts = "Win の claude アカウント";
    windowsClaudeDesktop = "Win の Claude Desktop";
    devTracker = "Dev Tracker";
    onePassword = "1Password";
    opReasonSshRelay = "SSH の中継";
    askReason = "ask-reason";
    windowsAskReason = "Win の ask-reason";
    windowsLinkPicker = "Win の link-picker";
    ntn = "ntn";
    windowsNtn = "Win の ntn";
    glab = "glab (GitLab CLI)";
    windowsGlab = "Win の glab";
    windowsAwsCli = "Win の AWS CLI";
    windowsGcloud = "Win の gcloud";
    windowsMupdf = "Win の MuPDF";
    codex = "Codex CLI";
    windowsCodex = "Win の Codex CLI";
    agy = "Antigravity (agy)";
    windowsAgy = "Win の Antigravity (agy)";
    windowsOpenssh = "Win の OpenSSH";
    windowsTailscale = "Win の Tailscale";
    windowsSshd = "Win の sshd";
    windowsThorium = "Win の Thorium";
    windowsOrca = "Win の Orca";
    windowsChrome = "Win の Chrome";
    windowsOnePassword = "Win の 1Password";
    gitIdentity = "git の名前とメール";
    windowsEverything = "Win の Everything";
    windowsSevenZip = "Win の 7-Zip";
    windowsNotionApp = "Win の Notion";
    windowsDiscord = "Win の Discord";
    windowsObsStudio = "Win の OBS Studio";
    windowsSlack = "Win の Slack";
    windowsFirefox = "Win の Firefox";
    windowsGoogleDrive = "Win の Google Drive";
    windowsGeminiDesktop = "Win の Gemini";
    windowsScreenToGif = "Win の ScreenToGif";
    windowsVoicemeeter = "Win の Voicemeeter";
    windowsRufus = "Win の Rufus";
    windowsTreeSize = "Win の TreeSize";
    windowsLine = "Win の LINE";
    windowsVsCode = "Win の VS Code";
    windowsPower = "Win の電源";
    windowsGoogleImeOnly = "Win の IME (Google だけ)";
    windowsUtf8Locale = "Win の UTF-8";
    windowsOneDriveRemoval = "Win の OneDrive を外す";
    windowsWsl = "Win の WSL (u24)";
    windowsPrivacy = "Win のプライバシー";
    windowsCuaDriver = "Win の Cua Driver";
    windowsPjpd = "Win の pJPD";
  };

  # Windows の runner が手順の gate で読む道具 (win/README.md の「ホストの値」の一覧と同じ)。ホストの要約は、dotfiles-private の
  # win/hosts/*.toml (Windows のホストの値) のページに、この道具だけを箱にして出す。runner に道具を足したら、ここにも足す。
  # 表 (tools) の道具 (runner の印) と、下の runnerOnlyTools の道具 (Nix の option が無い) の両方を並べる
  runnerTools = [
    "windowsClaudeCode"
    "windowsHerdr"
    "windowsT3Code"
    "privateSkills"
    "herdrHub"
    "windowsClaudeAccounts"
    "windowsClaudeDesktop"
    "devTracker"
    "onePassword"
    "opReasonSshRelay"
    "windowsNtn"
    "windowsGlab"
    "windowsAwsCli"
    "windowsGcloud"
    "windowsMupdf"
    "windowsCodex"
    "windowsAgy"
    "windowsOpenssh"
    "windowsTailscale"
    "windowsSshd"
    "windowsTypeClipboard"
    "windowsAskReason"
    "windowsLinkPicker"
    "windowsCcPages"
    "windowsThorium"
    "windowsOrca"
    "windowsChrome"
    "windowsOnePassword"
    "gitIdentity"
    "windowsEverything"
    "windowsSevenZip"
    "windowsNotionApp"
    "windowsDiscord"
    "windowsObsStudio"
    "windowsSlack"
    "windowsFirefox"
    "windowsGoogleDrive"
    "windowsGeminiDesktop"
    "windowsScreenToGif"
    "windowsVoicemeeter"
    "windowsRufus"
    "windowsTreeSize"
    "windowsLine"
    "windowsVsCode"
    "windowsPower"
    "windowsGoogleImeOnly"
    "windowsUtf8Locale"
    "windowsOneDriveRemoval"
    "windowsWsl"
    "windowsPrivacy"
    "windowsCuaDriver"
    "windowsPjpd"
    "pjpPrivateRepos"
    "windowsGh"
  ];

  # Windows の runner だけが読む道具 (dotfiles-private の docs/adr/111_win_runner_without_gh_*)。Nix の option を持たず、group.json にも
  # 入らない (Linux の setup は読まない。Linux で private な repo を読めない PC は、ローカルの flake で扱う)。runner の groups.json (flake の
  # lib.windowsGroups) と、ホストの要約の Windows のホストのページにだけ出る。Windows のアプリと設定の道具 (windowsXxx) もここ (前は
  # WSL の setup が win/ を配るマシンの option dotfiles.wsl.windowsFiles.<名前>.enable も持っていたが、その仕組みをやめて外した)
  #   key         groups.json の tools のキーと、ホストの値 (win/hosts/*.toml) の [tools] の名前
  #   label・short  表とポップアップに出す名前・ホストの要約の図の箱に出す短い名前
  #   minimum     minimum に入るか (all には必ず入る)
  #   windows     ホストの要約の図で「Windows のアプリ」の列に置くか (winTool の道具)
  #   requires    効く条件 (runner の道具の key)。ホストの要約で、off なら「–」(効かない) と見せるだけで、runner は止めない
  #   requiredBy  この道具が off なのに on にできない道具 (runner の道具の key → わけ)。runner はホストの値を読むときに止め (終了コード 2)、
  #               ホストの要約は評価で止める。わけは runner の止める文に出す
  runnerOnlyTools = [
    (winTool "windowsClaudeCode" "Windows の Claude Code" { })
    (winTool "windowsHerdr" "Windows の herdr-app・herdr-core" { })
    # Windows の T3 Code (desktop app と設定)。Windows の runner の手順 t3-code・t3-code-settings が読む
    (winTool "windowsT3Code" "Windows の T3 Code" { })
    # Windows の claude-account (複数アカウント管理。登録済みアカウントがある初回 apply で UAC の確認が出る)。
    # Windows の runner の手順 claude-accounts が読む。Windows の Claude Code を入れるマシンでだけ効く
    (winTool "windowsClaudeAccounts" "Windows の claude-account (複数アカウント)" {
      requires = [ "windowsClaudeCode" ];
    })
    # Windows の Claude Desktop (winget の Anthropic.Claude の MSIX。Cowork も使う)。入れるときに UAC の確認 (管理者の権限) が出る。
    # all でだけ既定 on (almost・minimum では off)。Windows の runner の手順 claude-desktop だけが読む switch
    (winTool "windowsClaudeDesktop" "Windows の Claude Desktop (MSIX)" {
      allOnly = true;
    })
    (winTool "windowsNtn" "Windows の ntn" { })
    # Windows の GitLab CLI (glab。winget の GLab.GLab。user スコープの Inno Setup)。Windows の runner の手順 glab が入れて揃える
    (winTool "windowsGlab" "Windows の GitLab CLI (glab)" { })
    # Windows の AWS CLI (aws。winget の Amazon.AWSCLI。user スコープの MSI)。Windows の runner の手順 aws-cli が入れて揃える
    (winTool "windowsAwsCli" "Windows の AWS CLI (aws)" { })
    # Windows の Google Cloud CLI (gcloud。GCS の bundled-python zip を固定 SHA-256 で展開)。Windows の runner の手順 gcloud が入れて揃える
    (winTool "windowsGcloud" "Windows の Google Cloud CLI (gcloud)" { })
    # Windows の MuPDF (mutool。公式 Windows 配布 zip を固定 SHA-256 で展開)。Windows の runner の手順 mupdf が入れて揃える
    (winTool "windowsMupdf" "Windows の MuPDF (mutool)" { })
    (winTool "windowsCodex" "Windows の Codex CLI" { })
    (winTool "windowsAgy" "Windows の Antigravity (agy)" { })
    # Windows の OpenSSH を dotfiles が固定した版 (winget の Microsoft.OpenSSH.Preview) に入れ替える。Windows には OpenSSH (System32) が
    # 初めから入っているので、版を上げるのは minimum の役目にしない (UAC の確認が出て、Windows Installer の不調な PC では落ちる)
    (winTool "windowsOpenssh" "Windows の OpenSSH (固定した版)" { })
    # tailnet にログインして使う VPN の道具
    (winTool "windowsTailscale" "Windows の Tailscale" { })
    # tailnet から鍵でだけ入れる sshd。PC に外から入る口を開ける
    (winTool "windowsSshd" "Windows の sshd (Tailscale から鍵で入る)" { })
    # 自作のアプリ type-clipboard (個人の GitHub の repo の Release の exe)
    (winTool "windowsTypeClipboard" "Windows の type-clipboard" { })
    # 自作の OSS ask-reason (エージェントが人に何かを求めるコマンドを打つ直前に、理由の窓を出す。個人の GitHub の repo の Release の per-user の
    # MSI で、UAC は出ない) と、Windows の Claude Code・Codex・agy への hook の登録。on のホストで、runner が入れて hook を登録し、off なら
    # dotfiles が置いた hook を外す。WSL の側 (askReason) と同じ PC で両方を on にする (WSL の窓も Windows の ask-reason.exe が出す)
    (winTool "windowsAskReason" "Windows の ask-reason (理由の窓) と、Windows のエージェントへの hook" { })
    # 自作の OSS link-picker (リンクを開くたびに、開くブラウザの profile と仮想デスクトップを選ぶ窓を出す。既定のブラウザにして使う。個人の
    # GitHub の repo の Release の per-user の MSI で、UAC は出ない)。on のホストに入れて揃える。既定のブラウザにするのは人 (Windows は
    # アプリに既定を替えさせない)。導入方式と MSI の任意の部品は、ホストの値の [linkPicker] で選ぶ
    (winTool "windowsLinkPicker" "Windows の link-picker (リンクを開くブラウザと profile を選ぶ窓)" { })
    # 自作の OSS cc-pages (cc-page のページを見せるローカルの web ビューア。個人の GitHub の repo の Release の zip)。exe を置き、ログオンの
    # task で cc-pages serve を常駐させる。既定は Linux の ccPages (dotfiles.ccPages.enable) と同じく all だけ on。Windows の runner の手順
    # cc-pages だけが読む switch (待ち受けの port はホストの値の [ccPages] port で、status line と footer の規則はこの switch によらず読む)
    (winTool "windowsCcPages" "Windows の cc-pages (exe とログオンの task の serve)" { })
    # Windows の Thorium Reader (winget の EDRLab.Thorium。user スコープ)。Windows の runner の手順 thorium だけが読む switch
    (winTool "windowsThorium" "Windows の Thorium Reader" { })
    # Windows の Orca (stablyai/orca の desktop app。winget の StablyAI.Orca。user スコープの nullsoft)。Windows にだけ効く switch で、on の
    # ホストに Orca を入れ、Orca のユーザーの設定 (テレメトリを切る環境変数・CLI の置き場の PATH) を揃える (Orca のハブ ~/o は herdrHub も要る)
    (winTool "windowsOrca" "Windows の Orca" { })
    # Windows の Google Chrome (winget の Google.Chrome。machine スコープの MSI で、入れるときだけ UAC の確認が出る)。入っていなければ入れるだけで、
    # 版は固定しない (Chrome が自分で上げる)。UAC の確認を通せない PC (会社の PC など) があるので minimum に入れない (使うホストが書く。
    # windowsAgy の /browser も要る)。Windows の runner の手順 chrome が読む
    (winTool "windowsChrome" "Windows の Google Chrome" {
      requiredBy.windowsAgy = "Antigravity (agy) の /browser がローカルの Google Chrome (v144+) へ接続する";
    })
    # Windows の 1Password のデスクトップアプリ (winget の AgileBits.1Password の MSIX。UAC は出ない)。入っていなければ入れるだけで、版は固定しない
    # (1Password が自分で上げる)。Windows の runner の手順 1password だけが読む switch。1Password を使う設定
    # (onePassword。WSL の op の wrapper・git の署名・SSH の agent) とは別の switch (アプリを入れるだけで、設定には触らない)
    (winTool "windowsOnePassword" "Windows の 1Password (デスクトップアプリ)" { })
    # winget のアプリ (版を固定しない。入っていなければ入れるだけ。win/README.md の「winget のアプリ」)。アプリごとの switch で、
    # windowsVsCode は all だけ既定 on (almost・minimum では off)、ほかは almost・all で既定 on・minimum では off。
    # Windows の runner の手順 (アプリごとに 1 つ。runner の steps/ensure.rs) だけが読む switch
    (winTool "windowsEverything" "Windows の Everything" { })
    (winTool "windowsSevenZip" "Windows の 7-Zip" { })
    (winTool "windowsNotionApp" "Windows の Notion (デスクトップ版)" { })
    (winTool "windowsDiscord" "Windows の Discord" { })
    (winTool "windowsObsStudio" "Windows の OBS Studio" { })
    (winTool "windowsSlack" "Windows の Slack" { })
    # Firefox の日本語版 (winget の Mozilla.Firefox.ja)。machine スコープの nullsoft なので、入れるときに UAC の確認が出る
    (winTool "windowsFirefox" "Windows の Firefox" { })
    # Google Drive for desktop (winget の Google.GoogleDrive)。manifest は exe で Scope が machine だけなので、入れるときに UAC の確認が出る
    (winTool "windowsGoogleDrive" "Windows の Google Drive" { })
    # Gemini のデスクトップ版 (winget の Google.GeminiDesktop)。manifest は nullsoft で Scope が user なので、このユーザーに入る (UAC は出ない)
    (winTool "windowsGeminiDesktop" "Windows の Gemini (デスクトップ版)" { })
    (winTool "windowsScreenToGif" "Windows の ScreenToGif" { })
    (winTool "windowsVoicemeeter" "Windows の Voicemeeter Banana" { })
    # USB にイメージを書く道具。portable の exe でこのユーザーに入る (UAC は入れるときには出ず、Rufus を起こすたびに出る)
    (winTool "windowsRufus" "Windows の Rufus" { })
    # TreeSize Free (winget の JAMSoftware.TreeSize.Free。ディスクのどこが場所を取っているかを見る道具)。manifest は inno で Scope に user と machine が
    # あり、winget は既定で user を選ぶので、このユーザーに入る (UAC は出ない)
    (winTool "windowsTreeSize" "Windows の TreeSize Free" { })
    # LINE のデスクトップ版。winget の source に無く、Microsoft Store の source (msstore) の XPFCC4CD725961 から入れる (このユーザーに入り、UAC は出ない)
    (winTool "windowsLine" "Windows の LINE" { })
    # Visual Studio Code (winget の Microsoft.VisualStudioCode)。manifest は inno で Scope に user と machine があり、
    # winget は既定で user を選ぶので、このユーザーに入る (UAC は出ない)。入れた後は自動更新するため版は固定しない。
    # インストールのみ (設定・拡張機能の同期は含めない)。all でだけ既定 on (almost・minimum では off)
    (winTool "windowsVsCode" "Windows の Visual Studio Code" {
      allOnly = true;
    })
    # Windows の設定 (新しい PC の手順の手作業を移したもの)。電源の値はホストの値の [power]。
    # windowsOneDriveRemoval 以外は almost・all で既定 on・minimum で off
    (winTool "windowsPower" "Windows の電源とスクリーンセーバー (ホストの値の [power])" { })
    (winTool "windowsGoogleImeOnly" "Windows の日本語の入力方式を Google 日本語入力だけにする" { })
    # 既定の文字コード (ACP・OEMCP・MACCP) を UTF-8 にする。HKLM を書くので UAC の確認が出て、効くのは再起動の後
    (winTool "windowsUtf8Locale" "Windows の既定の文字コードを UTF-8 にする (UAC・再起動)" { })
    # OneDrive の削除は未対応の環境が残るため、all でだけ既定 on (almost・minimum では off)
    (winTool "windowsOneDriveRemoval" "Windows の OneDrive を外す (リンクしていなければ)" {
      allOnly = true;
    })
    # WSL を入れ、distro (ホストの値の [wsl]。既定は Ubuntu-24.04 を u24 の名前で) を入れる。WSL の機能を入れるときだけ UAC の確認が出て、
    # 効くのは再起動の後。distro の初めてのユーザーを作るのは対話なので手作業。Windows の runner の手順 wsl だけが読む switch
    (winTool "windowsWsl" "Windows に WSL と distro (ホストの値の [wsl]) を入れる (UAC・再起動)" { })
    # プライバシーの設定 (新しい PC のセットアップの「デバイスのプライバシー設定の選択」で選ぶもの) を共有しない側に揃える。このユーザーの値は
    # privacy-user、PC 全体の値は privacy-machine (UAC の確認が出る) が書く。Windows の runner の 2 つの手順だけが読む switch
    (winTool "windowsPrivacy" "Windows のプライバシーの設定を共有しない側に揃える (PC 全体のものは UAC)" { })
    # Windows の画面自動操作 (Cua Driver MCP。dotfiles 段 2 の画面設定を 3 AI から操作する)。all でだけ既定 on (almost・minimum では off)。
    # バイナリと Capability Manifest は runner の手順 cua-driver が配置し、3 AI (claude-files・agy-files・codex-config) が隔離配布する
    (winTool "windowsCuaDriver" "Windows の Cua Driver MCP (画面設定の自動操作)" {
      allOnly = true;
    })
    # 自作のアプリ pJPD (インタラクティブ構成図エディタのデスクトップアプリ。個人の GitHub の repo の Release の per-user の MSI で、
    # UAC は出ない)。almost・all で既定 on (minimum では off)。導入方式と .json ディスパッチャの登録は、ホストの値の [pjpd] で選ぶ
    (winTool "windowsPjpd" "Windows の pJPD (構成図エディタ)" { })
    {
      key = "pjpPrivateRepos";
      label = "pollenjp の private な repo (dotfiles-private・agent-skills-private) (Windows)";
      short = "pollenjp の private repo";
      minimum = false;
      # 集約ハブ (herdrHub) は要らない: ハブと子の道具・mod pjp-spaces・土台の skill は公開の dotfiles にある (dotfiles-private の ADR 124)
      requiredBy = {
        privateSkills = "agent-skills-private の clone を読む";
        opReasonSshRelay = "中継のファイルを置く手順 ssh-config が dotfiles-private の ssh/ を読む";
      };
    }
    {
      key = "windowsGh";
      label = "Windows の GitHub CLI (gh) の導入とログイン";
      short = "Win の gh";
      minimum = false;
      requiredBy = {
        pjpPrivateRepos = "pollenjp の private な repo を gh の資格情報で clone・更新する";
      };
    }
  ];

  # runner の止める条件の表 (runner の道具の key → 要る道具の key → わけ)。tools の runnerRequires と、runnerOnlyTools の requiredBy を
  # 合わせる。どちらも書いた組は無い (tests/groups.nix が、key が全部 runnerTools にあることを見る)
  runnerDeps = builtins.zipAttrsWith (_: builtins.foldl' (a: b: a // b) { }) (
    map (t: { ${t.key} = t.runnerRequires; }) (builtins.filter (t: t.runnerRequires != { }) tools)
    ++ builtins.concatMap (
      r:
      map (k: {
        ${k} = {
          ${r.key} = r.requiredBy.${k};
        };
      }) (builtins.attrNames r.requiredBy)
    ) runnerOnlyTools
  );

  # runner の「いずれか 1 つ以上が on」の止める条件の表 (runner の道具の key → [ { tools; why; } ])
  runnerDepsAny = builtins.listToAttrs (
    map (t: {
      name = t.key;
      value = t.runnerRequiresAny;
    }) (builtins.filter (t: t.runnerRequiresAny != [ ]) tools)
  );

  # skill の依存 (dotfiles-private の ADR 124)。skill の名前 → OS ごとに要る道具の key の並び。要る道具のどれかが off のホストでは、その
  # skill を Claude Code の一覧に出さない (表に無い skill は、いつも出す)。Windows は runner の道具の key (ホストの値の [tools] と groups.json の
  # 既定で引く。runner の手順 claude-files が読む)、Linux は表 (tools) の道具の key (option の path で引く。home/modules/claude.nix が
  # linuxSkillOn で読む)。Windows の runner だけが意味を持たせる道具 (herdrHub) があるので、OS ごとに書く。SKILL.md の frontmatter には書かない
  # (表を 1 つに保つ。Nix は YAML を読めない)。key が表にあることと、skill が nix/files/claude/skills/ にあることは tests/groups.nix が見る
  #
  # ハブと子の土台の skill (と、その hc の pack の入口 pjp-pack-hc) は、Windows では集約ハブ (herdrHub。herdr-app のハブ) のホスト、
  # Linux では hc が入るホスト (herdrCore。子が動く所と Linux のハブ) に出す
  #
  # Orca のハブの skill (pjp-orca-hub) は土台の pjp-hc-hub を読み替えて使うので、Windows では Orca (windowsOrca) と pjp-hc-hub の
  # 両方が要る。Linux には Orca の道具の switch が無いので、土台と同じ herdrCore
  skills =
    let
      hubAndChild = {
        windows = [ "herdrHub" ];
        linux = [ "herdrCore" ];
      };
    in
    {
      pjp-hc-child = hubAndChild;
      pjp-hc-hub = hubAndChild;
      pjp-hc-hub-panel = hubAndChild;
      pjp-hc-hub-panel-qa = hubAndChild;
      pjp-orca-hub = {
        windows = [
          "windowsOrca"
          "herdrHub"
        ];
        linux = [ "herdrCore" ];
      };
      pjp-pack-hc = hubAndChild;
      pjp-dotfiles-gui-setup = {
        linux = [ ];
        windows = [ "windowsCuaDriver" ];
      };
    };

  # switch の無い基本の道具 (今の module が常に入れるもの。minimum の中)。外したいホストが出たら、そのとき switch を足して tools に移す
  base = [
    {
      key = "shell";
      label = "shell (fish・bash)";
      short = "fish・bash";
    }
    {
      key = "starship";
      label = "starship (prompt)";
      short = "starship";
    }
    {
      key = "git";
      label = "git";
      short = "git";
    }
    {
      key = "ssh";
      label = "ssh";
      short = "ssh";
    }
    {
      key = "vim";
      label = "vim と neovim";
      short = "vim・neovim";
    }
    {
      key = "tmux";
      label = "tmux";
      short = "tmux";
    }
    {
      key = "cli";
      label = "CLI (rg・fd・jq・fzf・gh・ghq など)";
      short = "CLI (rg・fzf・gh…)";
    }
    {
      key = "mise";
      label = "mise";
      short = "mise";
    }
    {
      key = "direnv";
      label = "direnv";
      short = "direnv";
    }
    {
      key = "python";
      label = "python";
      short = "python";
    }
  ];

  tools = [
    # WSL だけの道具 (WSL でないマシンでは、all でも既定で off)
    (tool "exeExecTrace" ".exe の起動の記録 (WSL)" [ "wsl" "exeExecTrace" "enable" ] { env = [ "wsl" ]; })
    (tool "mtuGuard" "eth0 の MTU の見張り (WSL)" [ "wsl" "mtuGuard" "enable" ] { env = [ "wsl" ]; })
    # minimum の道具 (どのグループでも既定で on)
    (tool "osCaBundle" "証明書の束を OS の信頼ストアに寄せる" [ "osCaBundle" "enable" ] { minimum = true; })
    (tool "cleanup" "使わない store path・mise の版の掃除" [ "cleanup" "enable" ] { minimum = true; })

    (tool "claude" "Claude Code 一式" [ "claude" "enable" ] { })
    # herdr-core の公式の配布物は Linux 版だけ (macOS は herdr-app が入れる)
    (tool "herdrCore" "herdr-core (hc)" [ "herdrCore" "enable" ] { env = [ "linux" ]; })
    # systemd の linger (setup の手順 linger が sudo loginctl enable-linger で有効にする)。herdr-core の server (user の service) を
    # ログアウトで止めないための道具なので、既定は herdrCore.enable に従う (ホストが herdrCore を足せば付いてくる。グループからは
    # on にならない。dotfiles-private の docs/adr/101_linger_with_herdr_core_* と ADR 109)
    (tool "linger" "systemd の linger (ログアウトしても user の service を止めない)" [ "linger" "enable" ] {
      env = [ "linux" ];
      follows = "herdrCore";
    })
    # herdr-app (desktop app) の Linux 版。窓の terminal は手元の herdr-core が持つので、herdrCore が off なら効かない
    (tool "herdrApp" "herdr-app (desktop app)" [ "herdrApp" "enable" ] {
      env = [ "linux" ];
      requires = [
        [
          "herdrCore"
          "enable"
        ]
      ];
    })
    (tool "cursorAgent" "cursor-agent" [ "cursorAgent" "enable" ] { })
    # T3 Code (CLI と常駐の service・設定)。公式の配布物は Linux 版だけ。claude のアカウント t3 と Claude の設定を前提にするので、
    # claude が off なら効かない
    (tool "t3Code" "T3 Code (t3 と t3code.service)" [ "t3Code" "enable" ] {
      env = [ "linux" ];
      requires = [
        [
          "claude"
          "enable"
        ]
      ];
    })
    (tool "privateSkills" "private な skill (agent-skills-private の clone)"
      [
        "privateSkills"
        "enable"
      ]
      {
        runnerRequiresAny = [
          {
            tools = [
              "windowsClaudeCode"
              "windowsAgy"
              "windowsCodex"
            ];
            why = "エージェントの skill 置き場 (Claude Code・Antigravity・Codex のいずれか)";
          }
        ];
      }
    )
    (tool "ccPages" "cc-pages" [ "ccPages" "enable" ] { })
    # Windows の集約ハブ (herdr-app のハブ) は、mod pjp-spaces と hc を入れる herdr-app と、ハブの会話のエージェント (Claude Code・Antigravity・
    # Codex のいずれか 1 つ以上。土台の skill を配る手順も) が要る。runner の側だけの依存にする (読むのは Windows の runner だけで、Linux の
    # setup と home-manager は herdr.hub.enable を読まない。前は Linux で旧 herdr のハブ ~/h を作っていたが、旧 herdr をやめて外した)
    (tool "herdrHub" "集約ハブ ~/h" [ "herdr" "hub" "enable" ] {
      runnerRequires = {
        windowsHerdr = "mod pjp-spaces と hc を入れる herdr-app";
      };
      runnerRequiresAny = [
        {
          tools = [
            "windowsClaudeCode"
            "windowsAgy"
            "windowsCodex"
          ];
          why = "ハブの会話のエージェントと土台の skill 配布先 (Claude Code・Antigravity・Codex のいずれか)";
        }
      ];
    })
    (tool "devTracker" "Notion Dev Tracker" [ "devTracker" "enable" ] {
      runnerRequires = {
        privateSkills = "Dev Tracker の skill と pjp ticket を持つ agent-skills-private";
      };
    })
    # WSL では Windows の 1Password を使い、git の署名の道具の場所を Windows のユーザー名で組み立てる
    (tool "onePassword" "1Password" [ "onePassword" "enable" ] { env = [ "windowsUser" ]; })
    # op-reason の SSH の中継 (Windows の logon の task と、ssh の設定の IdentityAgent・WSL の ssh の向け先)。鍵を使う ssh の通り道を
    # 替える。Windows の側は runner が置き、WSL + 1Password のマシンでだけ効く。Windows の runner の手順 op-reason・ssh-config と、WSL の option (home/modules/op-reason.nix) が同じ名前で引く
    (tool "opReasonSshRelay" "op-reason の SSH の中継" [ "opReason" "sshRelay" "enable" ] {
      env = [ "wsl" ];
      requires = [
        [
          "onePassword"
          "enable"
        ]
      ];
    })
    # ask-reason (エージェントが人に何かを求めるコマンドを打つ直前に、理由の窓を出す自作の OSS) と、Claude Code・Codex・agy への hook の
    # 登録 (home/modules/ask-reason.nix)。窓は Windows の ask-reason.exe が出すので、WSL だけで効く (WSL でない Linux では記録だけになり、
    # 待つ規則のコマンドは止まるので、true を書いても入れない)。Windows の側は runner の windowsAskReason
    (tool "askReason" "ask-reason (理由の窓) と、エージェントへの hook" [ "askReason" "enable" ] {
      env = [ "wsl" ];
    })
    (tool "ntn" "ntn (Notion の CLI)" [ "ntn" "enable" ] { })
    # GitLab の公式 CLI (glab)。Linux・macOS は nixpkgs の pkgs.glab を home.packages に入れ (認証設定は glab auth login に任せる)、
    # Windows は Windows の runner の手順 glab (win/glab/Install-Glab.ps1) が winget (GLab.GLab) の固定版を入れる
    (tool "glab" "glab (GitLab の CLI)" [ "glab" "enable" ] { })
    # OpenAI のコーディング エージェントの CLI。Linux・macOS は nix/pkgs/codex、Windows は Windows の runner の手順 codex
    # (win/codex/Install-Codex.ps1) が、同じ GitHub の release の package を同じ版 (nix/pkgs/codex/releases.json) で入れる
    (tool "codex" "Codex CLI (OpenAI)" [ "codex" "enable" ] { })
    # Google の Antigravity (agy) CLI と ~/.gemini/ の設定一式。Linux は mise (aqua:google-antigravity/antigravity-cli) と
    # home/modules/agy.nix + bootstrap-agy-*、Windows は winget (Google.AntigravityCLI) と Windows の runner の手順 agy* だけが読む switch
    (tool "agy" "Antigravity (agy) 一式" [ "agy" "enable" ] { })
    (tool "gitIdentity" "git の名前とメール (pollenjp・pollenjp-sub)" [ "git" "identity" "enable" ] { })
  ];

  groupNamed =
    name:
    let
      found = builtins.filter (g: g.name == name) groups;
    in
    if found == [ ] then throw "groups.nix: そんなグループは無い: ${name}" else builtins.head found;
in
{
  inherit
    groups
    groupNames
    removedGroups
    envs
    base
    tools
    runnerTools
    runnerOnlyTools
    runnerDeps
    runnerDepsAny
    skills
    groupNamed
    ;

  # Linux のホストで skill name を出すか (表に無い skill はいつも出す。表にある skill で linux が空なら Windows 専用なので出さない。
  # linux に道具があれば全部 on のときだけ出す)。cfg は config.dotfiles
  linuxSkillOn =
    cfg: name:
    if !(skills ? ${name}) then
      true
    else if (skills.${name}.linux or [ ]) == [ ] then
      false
    else
      builtins.all (
        k:
        let
          found = builtins.filter (t: t.key == k) tools;
        in
        if found == [ ] then
          throw "groups.nix: skills.${name}.linux の道具が表 (tools) に無い: ${k}"
        else
          builtins.foldl' (v: n: v.${n}) cfg (builtins.head found).option
      ) skills.${name}.linux;

  # グループ group に道具 t (tools・runnerOnlyTools の行) が入るか (follows の道具も、グループの集合としては同じ決まり)。
  # minimum ⊂ almost ⊂ all。allOnly = true の道具 (windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval・windowsVsCode) は all にだけ入る
  inGroup =
    group: t:
    if group == "all" then
      true
    else if group == "almost" then
      !(t.allOnly or false)
    else
      t.minimum;

  # 環境の条件 name がホストで成り立つか。cfg は config.dotfiles、isLinux はホストの system が Linux か
  envHolds =
    { cfg, isLinux }:
    name:
    {
      linux = isLinux;
      wsl = cfg.wsl.enable;
      windowsUser = !cfg.wsl.enable || cfg.wsl.onePassword.windowsUserName != null;
    }
    .${name};

  # dotfiles.group の値を確かめる (options.nix の apply)。やめたグループ (ADR 057) と知らない名前は、案内を出して評価を止める
  checkGroup =
    g:
    if builtins.elem g groupNames then
      g
    else if removedGroups ? ${g} then
      throw ''
        dotfiles.group = "${g}" は、もう使えません。設定グループは minimum・almost・all の 3 つ (道具の集合) になりました (dotfiles-private の ADR 109・168)。
        group = "minimum"; にして、使う道具の switch (claude.enable など) をホストのファイルに書いてください。${removedGroups.${g}}。
        書き方は dotfiles の nix/README.md の「設定グループ」の「前のグループから移す」にあります。
      ''
    else
      throw "dotfiles.group は ${builtins.concatStringsSep "・" groupNames} のどれかで書いてください: ${g}";
}
