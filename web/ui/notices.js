// The license notices of the fonts in web/fonts/, for the About page. The fonts come from the
// Google Fonts repository (github.com/google/fonts, folders ofl/alegreya, ofl/josefinsans and
// ofl/spectral); each folder has its OFL.txt next to the font file.

export const FONTS = Object.freeze([
  { name: "Josefin Sans", license: "fonts/josefin-sans/OFL.txt" },
  { name: "Spectral", license: "fonts/spectral/OFL.txt" },
  { name: "Alegreya", license: "fonts/alegreya/OFL.txt" },
]);

/** The notices of all fonts as one text: for each font, its name and its OFL.txt. */
export async function fontNotices(fetchText = (path) => fetch(path).then((response) => response.text())) {
  const parts = await Promise.all(
    FONTS.map(async (font) => `The interface uses the font ${font.name}.\n\n${(await fetchText(font.license)).trim()}`),
  );
  return parts.join("\n\n");
}
