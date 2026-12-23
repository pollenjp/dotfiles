# 画像を取り出して subagent に見せる

SKILL.md の手順 3 で、確かめる commit に画像 (pdf・svg も) が出たときに読む。画像の中の字と写っている画面は、差分の文には出ない。
全部を取り出して subagent に見せるまで、印を付けない。

```bash
todo='<手順 3 の 40 桁> …'   # 同じ shell で続けて打つなら要らない
out=$(mktemp -d)   # Claude Code なら scratchpad の下でよい
shopt -s nocasematch
for sha in ${todo}; do
  while IFS= read -r -d '' p; do   # -z: 日本語や空白を含むパスも、そのままの字で読む
    [[ ${p} =~ \.(png|jpe?g|gif|webp|svg|bmp|ico|tiff?|avif|heic|heif|pdf)$ ]] || continue
    git show "${sha}:${p}" >"${out}/${sha:0:7}-${p//\//_}"
  done < <(git show -z --name-only --diff-filter=AMR --format= "${sha}")
done
ls -l "${out}"
```

- Git LFS で持つファイルは、取り出すと pointer の文 (1 行目が `version https://git-lfs…`) になる。
  `git show "<sha>:<path>" | git lfs smudge -- "<path>" >"<out>/<名前>"` で中身を取り出し直す
- PowerShell の tool では、取り出す先を scratchpad の下に作り、バイトを崩さないよう
  `cmd /c "git show <sha>:<path> > <out>\<名前>"` で取り出す
