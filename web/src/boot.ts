/**
 * What the page does before anything else: takes the token out of the address
 * bar, and chooses the theme of the system if the server wrote none into the page.
 */
export function boot(): void {
  const address = new URL(location.href);
  if (address.searchParams.has('t')) {
    address.searchParams.delete('t');
    history.replaceState(history.state, '', address.pathname + address.search + address.hash);
  }
  const { dataset } = document.documentElement;
  // not a text: a media query of the browser
  dataset.theme ??= matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
}
