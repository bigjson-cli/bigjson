// The old address of the doors: `dom.ts` and `layers.ts` are strict themselves now.
export { h, say, sayAs } from './dom.ts';
export {
  type Dialog,
  type DialogAction as StrictAction,
  type MenuItem as StrictItem,
  openDialog,
  openMenu,
  openPopover,
  type Popover,
  toast,
} from './layers.ts';
