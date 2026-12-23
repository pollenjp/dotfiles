# skill と共通指示の <!-- @host: … --> の条件の名前と値が、render の実装 (pjp-render)・Nix の側 (lib/agent-render.nix)・home-manager が書く
# 状態のファイルでそろっているかを確かめる。flake.nix の checks (agent-render-host-state) から呼ぶ。
#
# ## 確かめること
#
#   - lib/agent-render.nix の hostFeatures (Nix が pjp-render の --host に渡す名前) が、pjp-render の条件の名前 (pjp-render host-features --all
#     の全部 on の行) と同じ並び
#   - ホストの設定から作った --host の字 (hostOf。Nix が配る skill) と、同じ設定の状態のファイル (group.json・video-offer.json) を pjp-render
#     host-features が読んだ字 (setup の手順が配る skill) が同じ
#   - 条件で中身が全部消える references の .md は、条件が off のホストの home に張らず、on なら張る
#   - 全部入りのホストに張る skill の元が、どれも実在する
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  agentRender = import ../lib/agent-render.nix { inherit lib pkgs; };
  configWith =
    args:
    (mkHome (
      {
        username = "tester";
        inherit system;
      }
      // args
    )).config;
  autoStart = {
    agents.videoOffer.autoStart.enable = true;
  };
  hosts = {
    minimum = configWith { };
    all = configWith { group = "all"; };
    autoStart = configWith ({ claude.enable = true; } // autoStart);
    allAutoStart = configWith ({ group = "all"; } // autoStart);
  };
  # 状態のファイル (エージェントを入れない minimum には video-offer.json が無い。無いものは写さない)
  copyState =
    dir: cfg: name:
    lib.optionalString (cfg.home.file ? ".local/state/dotfiles/${name}") ''
      cp ${pkgs.writeText name cfg.home.file.".local/state/dotfiles/${name}".text} ${dir}/${name}
    '';

  # 見本の skill (auto.md は videoAutoStart のホストだけの文) を張った home
  demo =
    args:
    (configWith (
      args
      // {
        modules = [
          (
            { config, ... }:
            {
              home.file = agentRender.buildPublicSkills {
                target = "claude";
                destPrefix = "demo";
                skillsDir = ./fixtures/agent-render-host;
                names = [ "pjp-demo" ];
                host = agentRender.hostOf config.dotfiles;
              };
            }
          )
        ];
      }
    )).home-files;
in
pkgs.runCommand "agent-render-host-state" { nativeBuildInputs = [ agentRender.pjpRender ]; } ''
  same() { # <名前> <ほしい字> <出た字>
    if [ "$2" != "$3" ]; then
      echo "FAIL $1: ほしいのは「$2」、出たのは「$3」" >&2
      exit 1
    fi
    echo "ok   $1 ($2)"
  }
  same "pjp-render と lib/agent-render.nix の条件の名前" \
    ${lib.escapeShellArg (lib.concatStringsSep " " agentRender.hostFeatures)} "$(pjp-render host-features --all | tail -n 1)"
  ${lib.concatStrings (
    lib.mapAttrsToList (name: cfg: ''
      mkdir ${name}
      ${copyState name cfg "group.json"}
      ${copyState name cfg "video-offer.json"}
      same "${name} のホストの値" ${lib.escapeShellArg (agentRender.hostArg (agentRender.hostOf cfg.dotfiles))} \
        "$(pjp-render host-features ${name}/group.json)"
    '') hosts
  )}
  files() { (cd "$1/demo/pjp-demo" && find -L . -type f | sort | tr '\n' ' '); }
  same "off のホストの見本の skill" "./SKILL.md ./references/base.md " "$(files ${demo { }})"
  same "on のホストの見本の skill" "./SKILL.md ./references/auto.md ./references/base.md " "$(files ${demo autoStart})"
  for source in ${
    lib.concatMapStringsSep " " (f: "${f.source}") (
      lib.attrValues (lib.filterAttrs (name: _: lib.hasInfix "/skills/" name) hosts.all.home.file)
    )
  }; do
    test -e "$source" || { echo "FAIL 張る元が無い: $source" >&2; exit 1; }
  done
  echo "ok   all のホストに張る skill の元が、どれも実在する"
  touch $out
''
