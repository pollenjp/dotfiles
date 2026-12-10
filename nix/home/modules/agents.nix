# 3 agent 横断 (Claude Code・Antigravity・Codex・privateSkills) の共通状態ファイル。
#
# 以前は claude.nix の `mkIf cfg.enable` の下に置かれていた共通状態ファイルを切り出し、
# `claude.enable || agy.enable || codex.enable || privateSkills.enable` のホストへ中立名で書き出す:
#
#   - ~/.local/state/dotfiles/git-via-gh.json       (常に書き出す。setup.sh と fetch 系 abbr/alias が読む)
#   - ~/.local/state/dotfiles/one-password.json     (常に書き出す。dotfiles.onePassword.enable)
#   - ~/.local/state/dotfiles/notion.json           (dotfiles.notion.{profile,routes,override})
#   - ~/.local/state/dotfiles/notion-tokens.json    (dotfiles.notion.tokens)
#   - ~/.local/state/dotfiles/heavy-jobs.json       (dotfiles.agents.heavyJobs.limitPercent)
#   - ~/.local/state/dotfiles/video-offer.json      (dotfiles.agents.videoOffer.autoStart.enable)
#   - ~/.local/state/dotfiles/iac-guard.json        (dotfiles.agents.iacGuard.enable)
#   - ~/.local/state/dotfiles/ssh-agent-notice.json (dotfiles.agents.sshAgentNotice.extraCommands)
#
# (op-reason.json は 1Password を使う全ホスト向けのため home/modules/op-reason.nix が常時書き出す)
{
  config,
  lib,
  ...
}:

let
  cfg = config.dotfiles;
  anyAgent = cfg.claude.enable || cfg.agy.enable || cfg.codex.enable || cfg.privateSkills.enable;
  notionTokens = import ../../lib/notion-tokens.nix { inherit lib; };
in
lib.mkMerge [
  # gitViaGh.enable の値。setup が GitHub から取るとき (bootstrap の clone / 取得と、本体の更新の fetch) に
  # nix/scripts/ の git_github が読み、true なら gh の資格情報を先に試す (TKT-221)。setup.sh は Nix より
  # 前にも走るので、jq を使わずに読める形 ({"enable":true} / {"enable":false}) にし、値によらず必ず書く。
  # エージェントを入れないホストでも setup が読むので、anyAgent の条件の外に置く。
  {
    home.file.".local/state/dotfiles/git-via-gh.json".text =
      builtins.toJSON { enable = cfg.agents.gitViaGh.enable; } + "\n";
  }

  # このホストで 1Password を使うか (onePassword.enable)。false は「シークレットの値をファイルに平文で書かない」決まりを努力義務に
  # 緩めてよいホストの印で、無い・読めないファイルは true と同じに扱われる。そのため false のホストにも、dotfiles でエージェントを
  # 入れないホスト (手で入れた claude が動く SSH 先など) にも置く (anyAgent の条件の外)。形は {"enable":<bool>} と改行だけで、
  # Windows の runner の手順 one-password と同じバイト列 (win/runner/tests/claude_parity.rs で突き合わせる)。
  {
    home.file.".local/state/dotfiles/one-password.json".text =
      builtins.toJSON { enable = cfg.onePassword.enable; } + "\n";
  }

  (lib.mkIf anyAgent {
    assertions = notionTokens.assertions cfg.notion.tokens;

    # Dev Tracker を使うのに Notion の宛先の既定 (profile) を選んでいないマシンでは、規則に当たらない
    # repo と repo の外で pjp ticket が「宛先が決まらない」で止まる。評価時に警告を出す。
    warnings = lib.optional (cfg.devTracker.enable && cfg.notion.profile == null) ''
      dotfiles.notion.profile が未設定です (Dev Tracker (dotfiles.devTracker.enable) が on のマシン。設定グループ all では既定で on)。
      規則 (routes) に当たらない repo と repo の外で、Notion へ書く skill (pjp-dev-tracker など) が止まります。
      このホストの mkHome (dotfiles-private に登録したファイルか、~/dotfiles/flake.nix に足した tmp) に
      notion.profile = "personal"; (か "work") を書いて switch してください
      (nix/README.md「Notion の宛先を host ごとに選ぶ」)。
    '';

    home.file = {
      # Notion へ書く skill の宛先 (プロファイル名と、このマシンだけの規則と上書き)。
      ".local/state/dotfiles/notion.json".text =
        builtins.toJSON {
          inherit (cfg.notion) profile routes override;
        }
        + "\n";

      # Notion の API キーを使うプロファイルと、その種類の宣言 (notion.tokens)。値 (token) は持たない (ADR 112)。
      ".local/state/dotfiles/notion-tokens.json".text = notionTokens.stateText cfg.notion.tokens;

      # 解説動画を答えを待たずに作り始めるか (agents.videoOffer.autoStart.enable。ADR 023)。
      ".local/state/dotfiles/video-offer.json".text =
        builtins.toJSON {
          autoStart = cfg.agents.videoOffer.autoStart.enable;
        }
        + "\n";

      # 重い処理の資源の上限の割合 (agents.heavyJobs.limitPercent。ADR 043)。
      ".local/state/dotfiles/heavy-jobs.json".text =
        builtins.toJSON {
          inherit (cfg.agents.heavyJobs) limitPercent;
        }
        + "\n";

      # 中で ssh を打つ道具の追加一覧 (agents.sshAgentNotice.extraCommands。ADR 029)。
      ".local/state/dotfiles/ssh-agent-notice.json".text =
        builtins.toJSON {
          inherit (cfg.agents.sshAgentNotice) extraCommands;
        }
        + "\n";

      # IaC の実物を変える操作を hook で止めるか (agents.iacGuard.enable)。
      ".local/state/dotfiles/iac-guard.json".text =
        builtins.toJSON {
          enable = cfg.agents.iacGuard.enable;
        }
        + "\n";
    };
  })
]
