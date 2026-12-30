// The chosen look goes on to every page and part that is shown here.
{
  const theme = document.documentElement.dataset.theme;
  for (const link of document.querySelectorAll('a[href*=".html"]')) link.search = `?theme=${theme}`;
  for (const frame of document.querySelectorAll('iframe')) {
    if (frame.srcdoc) frame.srcdoc = frame.srcdoc.replace('<html', `<html data-theme="${theme}"`);
    else frame.src += `?theme=${theme}`;
  }
}
