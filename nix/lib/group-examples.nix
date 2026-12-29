# 設定グループごとの作り物のホスト (dotfiles-private の docs/adr/109_host_groups_minimum_all_*)。
#
# flake の checks (minimum のホストを build し、minimum に入らない道具のものが無いことを確かめる。tests/group-minimum.nix。all のホストを
# 2 つ build し、全部 on でも止まらないことを確かめる) と、グループの説明の生成物 (nix/groups.md) が使う。homeConfigurations には
# 出さない (setup の一覧に出さない・--host で選ばせない)。名前と値は作り物 (ユーザー名・Windows のユーザー名は user)。
#
#   minimum         group = "minimum" (書かないホストと同じ)。WSL
#   minimum-claude  minimum に Claude Code だけを足したホスト (group = "minimum" と claude.enable = true。WSL)
#   almost-wsl      group = "almost"。WSL (Linux の道具は all と同じ。Windows だけ windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval・windowsVsCode が既定で off)
#   all-wsl         group = "all"。WSL (WSL だけの道具と SSH の中継も入る)
#   all-linux       group = "all"。WSL でない Linux (WSL だけの道具は、グループに入っても効かない)
#
# almost・all のホストは Dev Tracker も入るので、Notion の宛先を選んでおく (選ばないと評価のたびに警告が出る)。
{ mkHome }:

let
  host =
    args:
    mkHome (
      {
        username = "user";
        system = "x86_64-linux";
      }
      // args
    );
  wsl = {
    enable = true;
    windowsUserName = "user";
  };
in
{
  minimum = host {
    group = "minimum";
    inherit wsl;
  };
  minimum-claude = host {
    group = "minimum";
    inherit wsl;
    claude.enable = true;
  };
  almost-wsl = host {
    group = "almost";
    inherit wsl;
    notion.profile = "personal";
  };
  all-wsl = host {
    group = "all";
    inherit wsl;
    notion.profile = "personal";
  };
  all-linux = host {
    group = "all";
    notion.profile = "personal";
  };
}
