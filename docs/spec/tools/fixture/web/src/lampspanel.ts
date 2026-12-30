// A made-up panel.
const MOST_LAMPS = 3;
export function ask(name: string): boolean {
  return name.length < 9 && confirm(sure(name));
}

export class Panel {
  most = MOST_LAMPS;

  refresh(): void {
    this.count = 0;
  }

  #dim(): void {
    this.count = 1;
  }
}
