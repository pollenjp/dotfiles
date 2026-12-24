# WSL から起動された Windows の .exe を、起動元の祖先付きで記録するトレーサ (ADR 012)。
#
# bcc (BPF をその場でコンパイルして読み込む) を nixpkgs から取る。kmod は、WSL の
# カーネル (CONFIG_IKHEADERS=m) のヘッダを bcc が読むときの `modprobe kheaders` に要る。
#
# 記録するには root が要る。常時動かすのは systemd の system の unit
# (home/modules/exe-exec-trace.nix が生成し、setup の手順 exe-exec-trace が入れる)。
# 記録を読む `--pretty` は root も bcc も要らない。
#
# nix/pkgs の自作の道具のうち、これだけは Go でなく Python で書いている。BPF の C を、動いているカーネルのヘッダに合わせて
# bcc がその場でコンパイルする作りで、純 Go (cgo なし) から bcc は呼べない。Go にするには、build のときに clang で BPF を作る形
# (CO-RE) に書き直し、外の依存を足し、WSL のカーネルで root を取って確かめることになる。読み込めなくなると記録が止まるので、
# そこまでする理由ができるまで替えない。python と bcc が閉包に入るのは、wsl.exeExecTrace.enable のマシンだけ。
#
# python は -I (隔離モード) で動かす。root で動くので PYTHON* の環境変数と user site を見ない。
{
  writeShellApplication,
  python3,
  kmod,
}:

writeShellApplication {
  name = "pjp-exe-exec-trace";
  runtimeInputs = [
    (python3.withPackages (ps: [ ps.bcc ]))
    kmod
  ];
  text = ''
    exec python3 -I ${./exe_exec_trace.py} "$@"
  '';
}
