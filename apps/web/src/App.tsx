import { useState } from "react";

type Locale = "fa" | "en";

const copy = {
  fa: {
    direction: "rtl" as const,
    language: "fa-IR",
    eyebrow: "فضای شخصی دانشگاه",
    title: "دانشگاه،",
    highlight: "منظم‌تر از همیشه.",
    description:
      "UImate در حال آماده‌سازی است؛ یک فضای یکپارچه برای درس‌ها، تکالیف و برنامه روزانه دانشگاه.",
    status: "زیرساخت اولیه در حال ساخته‌شدن است",
    switch: "English",
    note: "فعلاً این صفحه فقط پوسته اولیه محصول است؛ هنوز به حساب کاربری یا داده واقعی متصل نیست.",
  },
  en: {
    direction: "ltr" as const,
    language: "en",
    eyebrow: "Your university workspace",
    title: "University life,",
    highlight: "more organized.",
    description:
      "UImate is taking shape: one clear workspace for courses, assignments, and your academic day.",
    status: "The foundation is being built",
    switch: "فارسی",
    note: "This is an initial application shell. It is not connected to accounts or live data yet.",
  },
};

export default function App() {
  const [locale, setLocale] = useState<Locale>("fa");
  const text = copy[locale];

  function toggleLocale() {
    const nextLocale = locale === "fa" ? "en" : "fa";
    setLocale(nextLocale);
    document.documentElement.lang = copy[nextLocale].language;
    document.documentElement.dir = copy[nextLocale].direction;
  }

  return (
    <main className="page-shell" dir={text.direction}>
      <header className="topbar">
        <a className="brand" href="/" aria-label="UImate home">
          <span className="brand-mark" aria-hidden="true">u</span>
          <span>UImate</span>
        </a>
        <button className="locale-button" type="button" onClick={toggleLocale}>
          {text.switch}
        </button>
      </header>

      <section className="hero" aria-labelledby="hero-title">
        <div className="hero-copy">
          <p className="eyebrow">
            <span className="status-dot" aria-hidden="true" />
            {text.eyebrow}
          </p>
          <h1 id="hero-title">
            {text.title}
            <span>{text.highlight}</span>
          </h1>
          <p className="description">{text.description}</p>
          <div className="status-line" role="status">
            <span className="status-indicator" aria-hidden="true" />
            {text.status}
          </div>
        </div>

        <aside className="preview-card" aria-label={locale === "fa" ? "پیش‌نمایش محصول" : "Product preview"}>
          <div className="preview-card-top">
            <span className="preview-label">UIMATE / 01</span>
            <span className="preview-orbit" aria-hidden="true" />
          </div>
          <div className="preview-symbol" aria-hidden="true">U</div>
          <div className="preview-footer">
            <span>STUDENT LIFE, IN SYNC</span>
            <span>2027</span>
          </div>
        </aside>
      </section>

      <footer className="footer-note">{text.note}</footer>
    </main>
  );
}
