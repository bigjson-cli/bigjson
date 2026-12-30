// `?theme=light` or `?theme=dark` at the end of the address chooses the look.
{
  const theme = new URLSearchParams(location.search).get('theme');
  if (theme) document.documentElement.dataset.theme = theme;
}
