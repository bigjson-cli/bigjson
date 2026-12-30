// The popup of the filter, and what it gives to its parts.
import type { FilterDraft } from './filterdraft.ts';
import type { Session } from './session.ts';

export interface FilterPopup {
  readonly isOpen: boolean;
  /** `field`: a new row for it, with the focus in its value. */
  open(options?: { field?: string }): void;
  /** The draft stays. */
  close(): void;
}

/** What the popup gives to its parts. Each part fills `host` and draws again when `changed` is called. */
export interface PopupPart {
  readonly host: HTMLElement;
  changed(): void;
  /** Gives the focus to its first box. */
  focus(): void;
  close(): void;
}

export interface PopupHost {
  readonly session: Session;
  readonly draft: FilterDraft;
  apply(): Promise<void>;
  showCode(): void;
}
