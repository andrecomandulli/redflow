import { EditorContent, useEditor, useEditorState } from "@tiptap/react";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import { Placeholder } from "@tiptap/extensions";
import StarterKit from "@tiptap/starter-kit";

const BASE = StarterKit.configure({
  heading: { levels: [2] },
  link: false,
  code: false,
  codeBlock: false,
  blockquote: false,
  horizontalRule: false,
});

/** Notes have checklists; templates don't, because other apps can't take them in. */
const extensionsFor = (checklists, placeholder) => [
  BASE,
  ...(checklists ? [TaskList, TaskItem.configure({ nested: true })] : []),
  Placeholder.configure({ placeholder }),
];

const icon = (children) => (
  <svg width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth="1.5"
    strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    {children}
  </svg>
);

// Name, what to look for to show it as on, what to do, and what to draw.
const TOOLS = [
  ["Bold", "bold", (c) => c.toggleBold(), <b>B</b>],
  ["Italic", "italic", (c) => c.toggleItalic(), <i>I</i>],
  ["Underline", "underline", (c) => c.toggleUnderline(), <u>U</u>],
  ["Strikethrough", "strike", (c) => c.toggleStrike(), <s>S</s>],
  ["Heading", "heading", (c) => c.toggleHeading({ level: 2 }), <b>H</b>],
  ["Bullet list", "bulletList", (c) => c.toggleBulletList(),
    icon(<path d="M7 4.5h8M7 9h8M7 13.5h8M3 4.5h.01M3 9h.01M3 13.5h.01" />)],
  ["Numbered list", "orderedList", (c) => c.toggleOrderedList(),
    icon(<path d="M8 4.5h7M8 9h7M8 13.5h7M2.5 3.5l1.2-.7v4M2.4 11.6c.3-.9 2-.9 2 .2 0 .9-2 1.5-2 2.7h2.1" />)],
  ["Checklist", "taskList", (c) => c.toggleTaskList(),
    icon(<><path d="M9.5 5h6M9.5 13h6M2.5 5l1.3 1.3L6.5 3.5" /><rect x="2.5" y="11" width="4" height="4" rx="1" /></>)],
];
const NO_CHECKLIST = TOOLS.filter(([, type]) => type !== "taskList");

/** Turns text from before formatting existed into paragraphs. */
function fromPlainText(body) {
  return {
    type: "doc",
    content: body.split("\n").map((line) => ({
      type: "paragraph",
      content: line ? [{ type: "text", text: line }] : [],
    })),
  };
}

function initialContent({ body, content, html }) {
  if (html) return html;
  if (content) {
    try {
      return JSON.parse(content);
    } catch {
      // Falls back to the text without formatting.
    }
  }
  return fromPlainText(body ?? "");
}

function Toolbar({ editor, tools, extra }) {
  const active = useEditorState({
    editor,
    selector: () => Object.fromEntries(tools.map(([, type]) => [type, editor.isActive(type)])),
  });
  return (
    <div className="toolbar" role="group" aria-label="Formatting">
      {tools.map(([name, type, command, label]) => (
        <button
          key={name}
          type="button"
          title={name}
          aria-label={name}
          aria-pressed={active[type]}
          // Keeps the text selected while the button is clicked.
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => command(editor.chain().focus()).run()}
        >
          {label}
        </button>
      ))}
      {extra?.(editor)}
    </div>
  );
}

/**
 * A text box with formatting. `values` is only read when the editor opens. Notes keep the
 * editor's own form (`content`); with `html`, the text is kept as HTML instead, which other
 * apps understand when it is pasted, and there are no checklists. `extra` adds controls to
 * the toolbar, given the editor.
 */
export default function TextEditor({
  values, onChange, html = false, label = "Note text", placeholder = "Write your note", extra,
}) {
  const editor = useEditor({
    extensions: extensionsFor(!html, placeholder),
    content: initialContent(values),
    editorProps: { attributes: { role: "textbox", "aria-multiline": "true", "aria-label": label } },
    onUpdate: ({ editor: e }) => {
      const body = e.getText({ blockSeparator: "\n" });
      onChange(html
        ? { body, html: e.isEmpty ? null : e.getHTML() }
        : { body, content: JSON.stringify(e.getJSON()) });
    },
  });

  return (
    <div className="text-editor">
      <Toolbar editor={editor} tools={html ? NO_CHECKLIST : TOOLS} extra={extra} />
      <EditorContent editor={editor} className="text-area" />
    </div>
  );
}
