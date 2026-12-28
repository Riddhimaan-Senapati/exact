import { writePng } from "@exact/clipboard";

export const grants = `clipboard.write`;

// A red pixel and a green one, with a text chunk that must not reach the pasteboard.
const picture = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAFHRFWHRDb21tZW50AHByaXZhdGUgbm90ZZRKUAkAAAAPSURBVHicY/jPwMDwnwEAB/8B/wF/iacAAAAASUVORK5CYII=";

export async function copyPicture(invalid: boolean): Promise<string> {
  const png = Uint8Array.from(atob(picture), (byte) => byte.charCodeAt(0));
  if (invalid) png[0] = 0;
  try {
    await writePng({ png });
    return "Copied";
  } catch (error) {
    return (error as { code?: string }).code ?? "Unknown error";
  }
}
