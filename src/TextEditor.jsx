import { EditorContent, useEditor, useEditorState } from "@tiptap/react";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import { Placeholder } from "@tiptap/extensions";
import StarterKit from "@tiptap/starter-kit";

const EXTENSIONS = [
  StarterKit.configure({
    heading: { levels: [2] },
    link: false,
    code: false,
    codeBlock: false,
    blockquote: false,
    horizontalRule: false,
  }),
  TaskList,
  TaskItem.configure({ nested: true }),
  Placeholder.configure({ placeholder: "Write your note" }),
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

function initialContent({ body, content }) {
  if (content) {
    try {
      return JSON.parse(content);
    } catch {
      // Falls back to the text without formatting.
    }
  }
  return fromPlainText(body);
}

function Toolbar({ editor }) {
  const active = useEditorState({
    editor,
    selector: () => Object.fromEntries(TOOLS.map(([, type]) => [type, editor.isActive(type)])),
  });
  return (
    <div className="toolbar" role="group" aria-label="Formatting">
      {TOOLS.map(([name, type, command, label]) => (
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
    </div>
  );
}

/** A text box with formatting. `values` is only read when the editor opens. */
export default function TextEditor({ values, onChange }) {
  const editor = useEditor({
    extensions: EXTENSIONS,
    content: initialContent(values),
    editorProps: { attributes: { role: "textbox", "aria-multiline": "true", "aria-label": "Note text" } },
    onUpdate: ({ editor: e }) =>
      onChange({ body: e.getText({ blockSeparator: "\n" }), content: JSON.stringify(e.getJSON()) }),
  });

  return (
    <div className="text-editor">
      <Toolbar editor={editor} />
      <EditorContent editor={editor} className="text-area" />
    </div>
  );
}
