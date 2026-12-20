/*!
 * Code block line numbers and copy toolbar.
 *
 * - Normal code blocks are wrapped into `.code-line` rows with `.code-ln`
 *   line numbers.
 * - Diff blocks (rendered by docsify-plugin-diff) reuse `.diff-line` rows;
 *   deletions are not numbered and get a `-` sign, additions get `+`.
 * - Shell-simulation blocks are left to their own plugin.
 * - Every block gets a copy button; copies skip deleted diff lines.
 *
 * Hidden `@@@` lines are intentionally not supported on this site.
 * Must run after docsify-plugin-diff and docsify-plugin-line-highlight.
 */
(function () {
  "use strict";

  function el(tag, cls, text) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function makeGutter(sign, num) {
    var frag = document.createDocumentFragment();
    frag.appendChild(el("span", "code-sign", sign || ""));
    frag.appendChild(
      el("span", "code-ln", num === null || num === undefined ? "" : String(num)),
    );
    return frag;
  }

  function numberDiff(pre) {
    var n = 0;
    pre.querySelectorAll(".diff-line").forEach(function (line) {
      if (line.querySelector(".code-ln")) return;

      var isDel = line.classList.contains("diff-del");
      var isAdd = line.classList.contains("diff-add");
      if (!isDel) n += 1;
      line.insertBefore(
        makeGutter(isDel ? "-" : isAdd ? "+" : "", isDel ? null : n),
        line.firstChild,
      );
    });
    pre.classList.add("code-line-numbered");
  }

  function numberNormal(pre) {
    var code = pre.querySelector("code");
    if (!code) return;

    var text = code.textContent.replace(/\r\n?/g, "\n");
    var textLines = text.split("\n");
    var htmlLines = code.innerHTML.split("\n");
    if (textLines.length && textLines[textLines.length - 1] === "") {
      textLines.pop();
    }
    if (htmlLines.length && htmlLines[htmlLines.length - 1].trim() === "") {
      htmlLines.pop();
    }

    code.innerHTML = "";
    textLines.forEach(function (_raw, i) {
      var row = el("span", "code-line");
      row.appendChild(makeGutter("", i + 1));
      var content = el("span");
      content.innerHTML = htmlLines[i] || "";
      row.appendChild(content);
      code.appendChild(row);
    });
    pre.classList.add("code-line-numbered");
  }

  function copyCode(pre) {
    var rows = pre.querySelectorAll(".code-line, .diff-line");
    var lines = [];

    if (rows.length) {
      rows.forEach(function (row) {
        if (row.classList.contains("diff-del")) return;
        var clone = row.cloneNode(true);
        clone.querySelectorAll(".code-sign, .code-ln").forEach(function (g) {
          g.remove();
        });
        lines.push(clone.textContent.replace(/\n+$/, ""));
      });
    } else {
      var code = pre.querySelector("code");
      if (code) {
        lines = code.textContent.replace(/\n+$/, "").split("\n");
      }
    }

    var text = lines.join("\n") + (lines.length ? "\n" : "");

    function fallback() {
      var ta = document.createElement("textarea");
      ta.value = text;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      try {
        document.execCommand("copy");
      } catch (e) {
        /* ignore */
      }
      document.body.removeChild(ta);
    }

    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(function () {}, fallback);
    } else {
      fallback();
    }
  }

  function addToolbar(pre) {
    if (pre.querySelector(".code-block-toolbar")) return;

    var bar = el("div", "code-block-toolbar");
    var copyBtn = el("button", "code-tool-btn", "");
    copyBtn.type = "button";
    copyBtn.title = "Copy code";
    copyBtn.setAttribute("aria-label", "Copy code");
    copyBtn.innerHTML =
      '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M16 1H4c-1.1 0-2 .9-2 2v14h2V3h12V1zm3 4H8c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h11c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2zm0 16H8V7h11v14z"/></svg>';
    copyBtn.addEventListener("click", function () {
      copyCode(pre);
      copyBtn.classList.add("is-copied");
      setTimeout(function () {
        copyBtn.classList.remove("is-copied");
      }, 1200);
    });
    bar.appendChild(copyBtn);
    pre.appendChild(bar);
  }

  function numberBlock(pre) {
    if (pre.__lineNumbersDone) return;
    pre.__lineNumbersDone = true;

    if (pre.classList.contains("shell-sim")) return;

    if (pre.classList.contains("file-tree")) {
      addToolbar(pre);
      return;
    }

    if (pre.classList.contains("diff-block")) {
      numberDiff(pre);
    } else {
      numberNormal(pre);
    }
    addToolbar(pre);
  }

  function apply() {
    document.querySelectorAll(".markdown-section pre").forEach(numberBlock);
  }

  if (window.$docsify && Array.isArray(window.$docsify.plugins)) {
    window.$docsify.plugins.push(function (hook) {
      hook.doneEach(function () {
        setTimeout(apply, 0);
      });
    });
  } else if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", apply);
  } else {
    apply();
  }
})();
