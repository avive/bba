// THE ONE WAY A SCREEN PUTS TEXT ON THE CLIPBOARD: true when it went, false
// when the browser refused (no permission, the page not in focus), so the
// screen says which.

export async function copyToTheClipboard(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}
