# ハブと子の道具 (pjp hub・pjp child・pjp mark・pjp pack・pjp mq)・skill と共通指示の render (pjp render) と入口 pjp (pkgs/pjp-tools。
# dotfiles-private の ADR 124)。
#
# 入れるのは、hc が入るホスト (dotfiles.herdrCore.enable。子が動く所と Linux のハブ。子は pjp child report・pjp mark を打つ)・
# agent-skills-private (旧 claude-skills) の道具を使うホスト (dotfiles.privateSkills.enable)・エージェント (Claude Code・Antigravity (agy)・
# Codex CLI) のどれかを使うホスト (setup の bootstrap-*-skills.sh が nix/scripts/agent-render.sh から pjp render で skill を render する。
# 設定グループ minimum にエージェントを足したホストにも入る)。agent-skills-private の道具 (pjp ticket など) も、入口の pjp から
# agent-skills-private の shim (pjp-skills。scripts/bootstrap-pjp.sh が ~/.cargo/bin に入れる) へ渡る。入口は公開の pjp の 1 つだけ
# (ホストによって pjp の中身が違う形にしない)
#
# pjp mq の、このホストだけの値 (dotfiles.mq.worker) を書いたホストには、~/.local/state/dotfiles/mq.host.toml も置く。
# ~/.config/pjp/mq.host.toml には scripts/bootstrap-mq-config.sh が張る (手で書いたファイルがあるかもしれない所を、home-manager に
# 上書きさせない)
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.dotfiles;
  pjpTools = pkgs.callPackage ../../pkgs/pjp-tools { };
  mqWorker = import ../../lib/mq-worker.nix { inherit lib; };
in
{
  config =
    lib.mkIf
      (
        cfg.herdrCore.enable
        || cfg.privateSkills.enable
        || cfg.claude.enable
        || cfg.agy.enable
        || cfg.codex.enable
      )
      {
        home.packages = [ pjpTools ];
        # dotfiles-ref.LINT.IfChange(mq-host-state-file)
        home.file.".local/state/dotfiles/mq.host.toml" = lib.mkIf (cfg.mq.worker != null) {
          # dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-mq-config.sh:mq-host-state-file)
          text = mqWorker.hostToml cfg.mq.worker;
        };
      };
}
