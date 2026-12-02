# homeConfiguration を組み立てるヘルパ。
# hosts/default.nix (型と sandbox)・dotfiles-private の nix/hosts/*.nix (lib/private-hosts.nix)・ローカル flake の tmp から、
# 1 マシン 1 回呼ぶ。
#
# home の pkgs には、nixpkgs の猶予の例外 (release-age.nix の一部の例外) の overlay を当て、消し時の警告を
# home-manager の warnings に出す (releaseAge は flake.nix が lib/release-age.nix を inputs で呼んだもの。ADR 032)。
#
# 組み立てたホスト (homeManagerConfiguration の結果) には hostSummary を足す: 設定グループ・道具の on/off と、その値が
# どこで決まったかの要約 (lib/host-summary/。ADR 057・109)。nix/scripts/private-host.sh (summary・summaries) と setup.sh
# (この PC の要約の古さ) が `homeConfigurations.<ホスト>.hostSummary` を評価して使う。足すのは attr 1 つで、activationPackage
# は変えない (読まれたときだけ評価する)。
{
  inputs,
  releaseAge,
  version ? import ./version.nix,
}:

let
  semverRe = "(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)";

  # minVersion 検査を通過した後に厳格な引数検査と homeManagerConfiguration 構築を行う本体。
  mkHomeInner =
    minVersion:
    {
      username,
      system,
      # macOS だけ home の親ディレクトリが異なる
      homeDirectory ?
        if inputs.nixpkgs.lib.hasSuffix "darwin" system then "/Users/${username}" else "/home/${username}",
      # WSL 固有の設定をまとめて渡す (dotfiles.wsl にそのまま入る)。
      # 有効な組み合わせが構造に出るよう、win/ の配布などは WSL の下に置いている。
      #
      #   wsl = {
      #     enable = true;
      #     windowsUserName = "alice";   # ホスト側 Windows のユーザー名 (例は作り物)
      #     windowsFiles.enable = true;
      #     windowsFiles.typeClipboard.enable = true;   # Windows に自作の type-clipboard を固定した版で入れる (既定は入れない)
      #     windowsFiles.ntn.enable = false;          # Windows に ntn を入れない (既定は winget で固定した版を入れる)
      #     windowsFiles.claudeCode.enable = false;   # Windows に Claude Code を入れない (既定は winget で固定した版を入れる)
      #     windowsFiles.openssh.enable = true;       # Windows の OpenSSH を winget で固定した版に入れ替える (既定は入れない。Windows の OpenSSH のまま)
      #     windowsFiles.tailscale.enable = true;     # Windows に Tailscale を winget で固定した版で入れる (既定は入れない)
      #     windowsFiles.sshd.enable = true;          # Windows に sshd を入れ、Tailscale から鍵でだけ入れる (既定は入れない)
      #     windowsFiles.sshd.authorizedKeys = [ "from=\"100.64.0.1\" ssh-ed25519 AAAA… phone" ];   # その鍵 (例は作り物。実機の鍵は dotfiles-private に書く)
      #     exeExecTrace.enable = true;   # .exe の起動を常時記録する (ADR 012。setup の手順が要る)
      #     mtuGuard.enable = true;       # eth0 の MTU を上限 (mtuGuard.maxMtu。既定 1350) まで下げ続ける (setup の手順が要る)
      #   };
      #
      # 省略すれば非 WSL マシン。個々の既定値は home/options.nix を参照。
      wsl ? { },
      # 1Password を使うか (dotfiles.onePassword にそのまま入る)。WSL ならホスト側 Windows の、
      # それ以外はこのマシンの 1Password で git の署名をする (ADR 022)。
      #
      #   onePassword.enable = true;
      #
      # 省略すれば使わない (署名の設定を書き出さない)。
      onePassword ? { },
      # Claude Code 固有のマシン設定 (dotfiles.claude にそのまま入る。enable・tokens。旧名の notion・devTracker 等も互換受理)。
      claude ? { },
      # private な skill 置き場 (dotfiles.privateSkills にそのまま入る。enable)。
      privateSkills ? { },
      # Notion Dev Tracker (dotfiles.devTracker にそのまま入る。enable。やめた inbox.enable も受けて警告する)。
      devTracker ? { },
      # Notion へ書く skill の宛先と API キーの宣言 (dotfiles.notion にそのまま入る。profile・routes・override・tokens)。
      notion ? { },
      # 3 agent 横断の共通設定 (dotfiles.agents にそのまま入る。gitViaGh・iacGuard・videoOffer・heavyJobs・sshAgentNotice)。
      agents ? { },
      # 設定グループ (dotfiles.group に入る。dotfiles-private の docs/adr/109_host_groups_minimum_all_*)。グループは道具の集合で、
      # グループに入る道具の switch が既定で on になる。
      #
      #   group = "minimum";   # minimum (どの PC にも初めからあってほしいもの。既定)・all (道具を全部)
      #
      # 省略すれば定義しない (option の既定の minimum のまま。ホストの要約は「選んでいない」と出す)。道具の switch は
      # claude・privateSkills・devTracker などの引数か modules (dotfiles.ntn.enable など) で足す・外す。
      group ? null,
      modules ? [ ],
    }:

    let
      exceptions = releaseAge system;
      pkgs = inputs.nixpkgs.legacyPackages.${system};
      summary = import ./host-summary { inherit (inputs.nixpkgs) lib; };
      hc = inputs.home-manager.lib.homeManagerConfiguration {
        # 効いている一部の例外が無ければ、素の pkgs のまま (普段の評価を変えない)
        pkgs = if exceptions.replaced == [ ] then pkgs else pkgs.appendOverlays exceptions.overlays;
        extraSpecialArgs = { inherit inputs; };
        modules = [
          ../home
          {
            home = { inherit username homeDirectory; };
            dotfiles = {
              inherit wsl claude onePassword;
            }
            // inputs.nixpkgs.lib.optionalAttrs (privateSkills != { }) { inherit privateSkills; }
            // inputs.nixpkgs.lib.optionalAttrs (devTracker != { }) { inherit devTracker; }
            // inputs.nixpkgs.lib.optionalAttrs (notion != { }) { inherit notion; }
            // inputs.nixpkgs.lib.optionalAttrs (agents != { }) { inherit agents; }
            // inputs.nixpkgs.lib.optionalAttrs (group != null) { inherit group; }
            // inputs.nixpkgs.lib.optionalAttrs (minVersion != null) { inherit minVersion; };
            inherit (exceptions) warnings;
          }
        ]
        ++ modules;
      };
      data = summary.data hc;
    in
    hc
    // {
      hostSummary = {
        inherit data;
        line = summary.line data;
        text = summary.text data;
        pages = name: summary.pages name data;
      };
    };
in
# 将来新しい引数がホスト定義に増えても、未知引数エラーや modules 評価より先に minVersion を検査する。
{ ... }@rawArgs:
let
  minVersion = rawArgs.minVersion or null;
  checkedMinVersion =
    if minVersion == null then
      null
    else if !(builtins.isString minVersion) || builtins.match semverRe minVersion == null then
      throw "mkHome の minVersion は SemVer (MAJOR.MINOR.PATCH) の文字列で書いてください"
    else if builtins.compareVersions version minVersion < 0 then
      throw "このホスト定義には dotfiles v${minVersion} 以上が必要です (現在の clone は v${version})。~/dotfiles/setup --self-update --update を実行してください"
    else
      minVersion;
in
builtins.seq checkedMinVersion (
  mkHomeInner checkedMinVersion (builtins.removeAttrs rawArgs [ "minVersion" ])
)
