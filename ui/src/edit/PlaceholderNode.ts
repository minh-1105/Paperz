import { Node } from "@tiptap/core";

export interface PlaceholderOptions {
  /** Fills the atom's element for a placeholder ID: KaTeX, a label or the raw token. */
  render: (id: string, dom: HTMLElement) => void;
}

/** A `⟦…⟧` placeholder in the editor: an inline atom, removed whole, never edited inside. */
export const PlaceholderNode = Node.create<PlaceholderOptions>({
  name: "placeholder",
  group: "inline",
  inline: true,
  atom: true,
  selectable: true,
  draggable: false,

  addOptions() {
    return {
      render: (id, dom) => {
        dom.textContent = `⟦${id}⟧`;
      },
    };
  },

  addAttributes() {
    return { id: { default: "" } };
  },

  parseHTML() {
    return [
      {
        tag: "span[data-placeholder]",
        getAttrs: (el) => ({ id: el.getAttribute("data-placeholder") ?? "" }),
      },
    ];
  },

  renderHTML({ node }) {
    return ["span", { "data-placeholder": String(node.attrs.id) }];
  },

  renderText({ node }) {
    return `⟦${String(node.attrs.id)}⟧`;
  },

  addNodeView() {
    return ({ node }) => {
      const dom = document.createElement("span");
      const id = String(node.attrs.id);
      dom.className = "atom";
      dom.setAttribute("contenteditable", "false");
      dom.dataset.placeholder = id;
      this.options.render(id, dom);
      return { dom };
    };
  },
});
