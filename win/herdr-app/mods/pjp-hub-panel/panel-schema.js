// panel.json の欄の決まり (欄の名前・型・要る欄)。正は dotfiles の nix/pkgs/pjp-tools/crates/pjp-panel-schema/panel.schema.json で、これはその写し
// (中身を手で直さない。正を直したら、正の中身を下の = の後ろへそのまま写す。win/herdr-app/pjp-hub-panel.test.mjs が同じかを見る)。
// 読むのは隣の panel-check.js (main.js の頭のコメントの「欄の検査」)
export const PANEL_SCHEMA = {
  "$comment": [
    "ハブの panel (herdr-app の mod pjp-hub-panel) が読む panel.json の欄の決まり (欄の名前・型・要る欄)。欄の意味は mod の main.js の頭のコメント",
    "このファイルが正で、pjp hub panel check・pjp mark hook stop (Rust の crate pjp-panel-schema が include_str! で持つ) と",
    "mod の写し (win/herdr-app/mods/pjp-hub-panel/panel-schema.js) が読む。写しと同じかは win/herdr-app/pjp-hub-panel.test.mjs が見る",
    "形: objects の 1 つが 1 つのオブジェクトの形。root がファイルの全体。fields の欄ごとに type (string・number・boolean・array・object を | で並べる)・",
    "of (array の要素の形の名前か型)・required (要る欄。null は無いとみる)。tag のある形は、その欄の値で variants の欄を足す (知らない値は誤り)",
    "name は誤りの行に出す呼び名"
  ],
  "root": "panel",
  "objects": {
    "panel": {
      "name": "panel.json の全体",
      "fields": {
        "version": { "type": "string|number" },
        "title": { "type": "string" },
        "updated": { "type": "string" },
        "questions": { "type": "array", "of": "question" },
        "sections": { "type": "array", "of": "section", "required": true }
      }
    },
    "question": {
      "name": "問い",
      "fields": {
        "id": { "type": "string", "required": true },
        "short": { "type": "string" },
        "title": { "type": "string" },
        "body": { "type": "string" },
        "options": { "type": "array", "of": "option", "required": true }
      }
    },
    "option": {
      "name": "問いの選択肢",
      "fields": {
        "label": { "type": "string", "required": true },
        "desc": { "type": "string" },
        "recommended": { "type": "boolean" },
        "answer": { "type": "string" }
      }
    },
    "section": {
      "name": "節",
      "tag": "type",
      "fields": {
        "type": { "type": "string", "required": true },
        "id": { "type": "string" },
        "title": { "type": "string" },
        "collapsed": { "type": "boolean" },
        "done": { "type": "boolean" }
      },
      "variants": {
        "work": { "rows": { "type": "array", "of": "workRow", "required": true } },
        "qa": { "items": { "type": "array", "of": "qaItem", "required": true } },
        "memo": { "items": { "type": "array", "of": "memoItem", "required": true } },
        "markdown": { "text": { "type": "string", "required": true } },
        "flow": { "rows": { "type": "array", "of": "flowRow", "required": true } },
        "tickets": { "rows": { "type": "array", "of": "ticketRow", "required": true } },
        "prs": { "rows": { "type": "array", "of": "prRow", "required": true } },
        "image": {
          "src": { "type": "string", "required": true },
          "width": { "type": "number" },
          "height": { "type": "number" },
          "caption": { "type": "string" },
          "marks": { "type": "array", "of": "mark" }
        },
        "mq": {
          "id": { "type": "string", "required": true },
          "title": { "type": "string", "required": true },
          "repos": { "type": "array", "of": "mqRepo", "required": true }
        }
      }
    },
    "workRow": {
      "name": "work の行",
      "fields": {
        "kind": { "type": "string" },
        "source": { "type": "string" },
        "id": { "type": "string|number" },
        "title": { "type": "string" },
        "url": { "type": "string" },
        "status": { "type": "string" },
        "state": { "type": "string" },
        "done": { "type": "boolean" },
        "ci": { "type": "string" },
        "who": { "type": "string" },
        "note": { "type": "string" },
        "steps": { "type": "array", "of": "workStep" },
        "children": { "type": "array", "of": "workRow" },
        "related": { "type": "boolean" }
      }
    },
    "workStep": {
      "name": "work の段",
      "fields": {
        "label": { "type": "string", "required": true },
        "state": { "type": "string" },
        "answer": { "type": "string" },
        "choices": { "type": "array", "of": "choice" }
      }
    },
    "choice": {
      "name": "段の選択肢",
      "fields": {
        "label": { "type": "string", "required": true },
        "answer": { "type": "string", "required": true }
      }
    },
    "qaItem": {
      "name": "Q&A の項目",
      "fields": {
        "id": { "type": "string", "required": true },
        "q": { "type": "string", "required": true },
        "at": { "type": "string" },
        "a": { "type": "string" },
        "open": { "type": "boolean" }
      }
    },
    "memoItem": {
      "name": "メモの項目",
      "fields": {
        "id": { "type": "string", "required": true },
        "label": { "type": "string", "required": true },
        "value": { "type": "string" },
        "kind": { "type": "string" },
        "at": { "type": "string" },
        "detail": { "type": "string" },
        "open": { "type": "boolean" },
        "children": { "type": "array", "of": "memoItem" }
      }
    },
    "flowRow": {
      "name": "flow の行",
      "fields": {
        "id": { "type": "string|number" },
        "label": { "type": "string" },
        "sub": { "type": "string" },
        "steps": { "type": "array", "of": "flowStep" }
      }
    },
    "flowStep": {
      "name": "flow の段",
      "fields": {
        "label": { "type": "string", "required": true },
        "state": { "type": "string" }
      }
    },
    "ticketRow": {
      "name": "tickets の行",
      "fields": {
        "id": { "type": "string|number" },
        "title": { "type": "string" },
        "url": { "type": "string" },
        "status": { "type": "string" },
        "note": { "type": "string" }
      }
    },
    "prRow": {
      "name": "prs の行",
      "fields": {
        "id": { "type": "string|number" },
        "title": { "type": "string" },
        "url": { "type": "string" },
        "state": { "type": "string" },
        "ci": { "type": "string" },
        "note": { "type": "string" }
      }
    },
    "mqRepo": {
      "name": "mq の repo",
      "fields": {
        "repo": { "type": "string", "required": true },
        "paused": { "type": "boolean" },
        "waiting": { "type": "string" },
        "lease": { "type": "string" },
        "merges": { "type": "array", "of": "mqItem" },
        "releases": { "type": "array", "of": "mqItem" },
        "actions": { "type": "array", "of": "choice" }
      }
    },
    "mqItem": {
      "name": "mq の項目",
      "fields": {
        "id": { "type": "string" },
        "label": { "type": "string", "required": true },
        "state": { "type": "string" },
        "note": { "type": "string" }
      }
    },
    "mark": {
      "name": "図の動き",
      "tag": "kind",
      "fields": {
        "kind": { "type": "string", "required": true },
        "color": { "type": "string" }
      },
      "variants": {
        "flow": {
          "x1": { "type": "number" },
          "y1": { "type": "number" },
          "x2": { "type": "number" },
          "y2": { "type": "number" },
          "speed": { "type": "number|string" }
        },
        "pulse": {
          "x": { "type": "number" },
          "y": { "type": "number" },
          "w": { "type": "number" },
          "h": { "type": "number" },
          "radius": { "type": "number" },
          "period": { "type": "number|string" }
        },
        "dot": {
          "x1": { "type": "number" },
          "y1": { "type": "number" },
          "x2": { "type": "number" },
          "y2": { "type": "number" },
          "period": { "type": "number|string" },
          "size": { "type": "number" }
        },
        "label": {
          "x": { "type": "number" },
          "y": { "type": "number" },
          "text": { "type": "string|number|boolean" },
          "size": { "type": "number" }
        }
      }
    }
  }
};
