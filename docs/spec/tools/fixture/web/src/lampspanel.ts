// A made-up panel.
export function ask(name: string): boolean {
  return confirm(sure(name));
}

export class Panel {
  refresh(): void {
    this.count = 0;
  }

  #dim(): void {
    this.count = 1;
  }
}
