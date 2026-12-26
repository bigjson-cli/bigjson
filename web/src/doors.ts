// The doors to the user: they take a `Text` and nothing else, so a text that is not in the
// catalogue does not compile. The same functions in `dom.ts` and `layers.ts` take any
// string. They are the old doors, and go when nobody uses them any more.
import { h as anyH } from './dom.ts';
import {
  openDialog as anyDialog,
  openMenu as anyMenu,
  openPopover as anyPopover,
  toast as anyToast,
  type Dialog,
  type DialogAction,
  type DialogOptions,
  type MenuItem,
  type Popover,
  type PopoverOptions,
} from './layers.ts';
import type { Text } from './text.ts';

/** The attributes that a user can read or hear. */
type Seen =
  | 'title'
  | 'placeholder'
  | 'alt'
  | 'aria-label'
  | 'aria-description'
  | 'aria-valuetext'
  | 'aria-roledescription'
  | 'aria-placeholder'
  | 'label'
  | 'value'
  | 'ariaDescription';
/** What would put words into an element past its children, or HTML. */
type Never =
  | 'textContent'
  | 'innerText'
  | 'outerText'
  | 'innerHTML'
  | 'outerHTML'
  | 'nodeValue'
  | 'text'
  | 'defaultValue'
  | 'ariaLabel'
  | 'ariaPlaceholder'
  | 'ariaRoleDescription'
  | 'ariaValueText';
type Props = { [name in Seen]?: Text | null | undefined } & { [name in Never]?: never } & {
  [name: string]: unknown;
};
type Child = Node | Text | null | undefined;
type Tag = keyof HTMLElementTagNameMap;

/** `h` of `dom.ts`, for texts of the catalogue. */
export const h: <T extends Tag>(
  spec: T | `${T}.${string}`,
  props?: Props,
  ...children: Child[]
) => HTMLElementTagNameMap[T] = anyH;

/** Puts a text in the place of what an element holds. */
export function say(element: Element, text: Text | ''): void {
  element.textContent = text;
}

/** The same for an attribute. */
export function sayAs(element: Element, name: Seen, text: Text): void {
  element.setAttribute(name, text);
}

export type { Dialog, Popover };
export type StrictAction = Omit<DialogAction, 'label'> & { label: Text };
export type StrictItem = Omit<MenuItem, 'label' | 'hint'> & { label: Text; hint?: Text };
export type StrictPopover = Omit<PopoverOptions, 'label'> & { label?: Text };
export type StrictDialog = Omit<DialogOptions, 'title' | 'actions'> & {
  title: Text;
  actions: StrictAction[];
};

export const toast: (text: Text) => void = anyToast;
export const openDialog: (options: StrictDialog) => Dialog = anyDialog;
export const openMenu: (anchor: Element, items: (StrictItem | '-')[], options?: StrictPopover) => Popover =
  anyMenu;
export const openPopover: (anchor: Element, content: Node, options?: StrictPopover) => Popover = anyPopover;
