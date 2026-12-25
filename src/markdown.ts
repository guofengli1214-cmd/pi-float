export function escapeHtml(raw: string): string {
  return raw
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

function renderInline(line: string): string {
  const escaped = escapeHtml(line);
  // Protect inline code spans first
  const codes: string[] = [];
  let text = escaped.replace(/`([^`]+)`/g, (_m, code) => {
    const idx = codes.length;
    codes.push(`<code>${code}</code>`);
    return `\u0000C${idx}\u0000`;
  });
  text = text.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  text = text.replace(/\*([^*\n]+)\*/g, '<em>$1</em>');
  text = text.replace(
    /\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g,
    '<a href="$2" target="_blank" rel="noopener noreferrer">$1</a>'
  );
  text = text.replace(/\u0000C(\d+)\u0000/g, (_m, i) => codes[Number(i)] ?? '');
  return text;
}

export function renderMarkdown(src: string): string {
  if (!src) return '';
  const blocks: string[] = [];
  const codeBlockRegex = /```([a-zA-Z0-9_-]*)\n([\s\S]*?)```/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;

  const pushProse = (segment: string) => {
    const lines = segment.split(/\r?\n/);
    let inUl = false;
    let inOl = false;
    let tableRows: string[] = [];

    const closeLists = () => {
      if (inUl) {
        blocks.push('</ul>');
        inUl = false;
      }
      if (inOl) {
        blocks.push('</ol>');
        inOl = false;
      }
    };

    const flushTable = () => {
      if (tableRows.length === 0) return;
      const rows = tableRows.filter((r) => !/^\s*\|?[\s:-]+\|[\s|:-]*$/.test(r));
      const htmlRows = rows
        .map((row, idx) => {
          const cells = row
            .replace(/^\|/, '')
            .replace(/\|$/, '')
            .split('|')
            .map((c) => renderInline(c.trim()));
          const tag = idx === 0 && rows.length > 1 ? 'th' : 'td';
          return `<tr>${cells.map((c) => `<${tag}>${c}</${tag}>`).join('')}</tr>`;
        })
        .join('');
      blocks.push(`<div class="md-table-wrap"><table>${htmlRows}</table></div>`);
      tableRows = [];
    };

    for (const rawLine of lines) {
      const trimmed = rawLine.trim();
      if (trimmed.includes('|') && trimmed.startsWith('|')) {
        closeLists();
        tableRows.push(trimmed);
        continue;
      } else {
        flushTable();
      }

      if (!trimmed) {
        closeLists();
        continue;
      }

      const hMatch = trimmed.match(/^(#{1,4})\s+(.*)$/);
      if (hMatch) {
        closeLists();
        const lvl = hMatch[1].length;
        blocks.push(`<h${lvl} class="md-h">${renderInline(hMatch[2])}</h${lvl}>`);
        continue;
      }

      if (trimmed.startsWith('> ')) {
        closeLists();
        blocks.push(`<blockquote>${renderInline(trimmed.slice(2))}</blockquote>`);
        continue;
      }

      const ulMatch = trimmed.match(/^[-*]\s+(.*)$/);
      if (ulMatch) {
        if (inOl) {
          blocks.push('</ol>');
          inOl = false;
        }
        if (!inUl) {
          blocks.push('<ul>');
          inUl = true;
        }
        blocks.push(`<li>${renderInline(ulMatch[1])}</li>`);
        continue;
      }

      const olMatch = trimmed.match(/^\d+\.\s+(.*)$/);
      if (olMatch) {
        if (inUl) {
          blocks.push('</ul>');
          inUl = false;
        }
        if (!inOl) {
          blocks.push('<ol>');
          inOl = true;
        }
        blocks.push(`<li>${renderInline(olMatch[1])}</li>`);
        continue;
      }

      closeLists();
      blocks.push(`<p>${renderInline(rawLine)}</p>`);
    }
    flushTable();
    closeLists();
  };

  while ((match = codeBlockRegex.exec(src)) !== null) {
    if (match.index > lastIndex) {
      pushProse(src.slice(lastIndex, match.index));
    }
    const lang = (match[1] || 'text').toLowerCase();
    const rawCode = match[2];
    const encoded = encodeURIComponent(rawCode);
    const isRunnable = ['bash', 'sh', 'shell', 'zsh'].includes(lang);
    blocks.push(
      `<div class="code-card">` +
        `<div class="code-head">` +
          `<span class="code-lang">${escapeHtml(lang)}</span>` +
          `<div class="code-actions">` +
            `<button class="code-btn" data-copy="${encoded}">复制</button>` +
            (isRunnable ? `<button class="code-btn run" data-run="${encoded}">执行</button>` : '') +
          `</div>` +
        `</div>` +
        `<pre><code>${escapeHtml(rawCode)}</code></pre>` +
      `</div>`
    );
    lastIndex = codeBlockRegex.lastIndex;
  }

  if (lastIndex < src.length) {
    pushProse(src.slice(lastIndex));
  }

  return blocks.join('');
}
