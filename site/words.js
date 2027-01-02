// The texts that scripts show. A page in another language than English has them in its head.

const own = document.getElementById('words');
const words = own ? JSON.parse(own.textContent) : {};
const language = document.documentElement.lang;

/** A text in the language of the page, with values in the place of their names in braces. */
export const word = (text, values = {}) => (words[text] ?? text).replace(/\{(\w+)\}/g, (all, name) => values[name] ?? all);

/** A number as the language of the page writes it. */
export const number = (value, digits = 0) => value.toLocaleString(language, { minimumFractionDigits: digits, maximumFractionDigits: digits });
