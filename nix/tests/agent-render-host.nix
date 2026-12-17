# skill と共通指示の <!-- @host: … --> の条件の名前が、render の実装 (pjp-render) と Nix の側 (lib/agent-render.nix の hostFeatures・
# lib/groups.nix の道具の key) でそろっているかを確かめる。flake.nix の checks (agent-render-host-state) から呼ぶ。
#
# ## 確かめること
#
#   - lib/agent-render.nix の hostFeatures (Nix が pjp-render の --host に渡す名前) が、pjp-render の条件の名前 (pjp-render host-features --all
#     の全部 on の行) と同じ並び (build で見る)
#   - hostFeatures の名前は、どれも lib/groups.nix の道具の key (group.json の tools に入る名前。setup の skill の手順が host-features で読む)
{ lib, pkgs }:

let
  agentRender = import ../lib/agent-render.nix { inherit lib pkgs; };
  groups = import ../lib/groups.nix;
  toolKeys = map (t: t.key) groups.tools;
  missing = builtins.filter (n: !(builtins.elem n toolKeys)) agentRender.hostFeatures;
in
assert lib.assertMsg (
  missing == [ ]
) "agent-render-host-state: lib/groups.nix の道具の key に無い条件: ${toString missing}";
pkgs.runCommand "agent-render-host-state" { nativeBuildInputs = [ agentRender.pjpRender ]; } ''
  want=${lib.escapeShellArg (lib.concatStringsSep " " agentRender.hostFeatures)}
  got=$(pjp-render host-features --all | tail -n 1)
  if [ "$got" != "$want" ]; then
    echo "FAIL pjp-render の条件の名前 ($got) と lib/agent-render.nix の hostFeatures ($want) が違う" >&2
    exit 1
  fi
  echo "ok   pjp-render と lib/agent-render.nix の条件の名前がそろっている ($want)"
  echo "ok   条件の名前は、どれも lib/groups.nix の道具の key"
  touch $out
''
