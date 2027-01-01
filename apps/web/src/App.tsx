import { useEffect, useState } from "react";

type Locale = "fa" | "en";
type Page = "overview" | "courses" | "assignments" | "calendar" | "announcements" | "settings";

const copy = {
  fa: {
    dir: "rtl" as const, lang: "fa-IR", brand: "UImate", workspace: "فضای دانشگاهی",
    greeting: "روزت رو با دید واضح‌تری شروع کن.", subtitle: "همه‌چیز برای مدیریت زندگی دانشگاهی، در یک فضای منظم.",
    nav: { overview: "نمای کلی", courses: "درس‌ها", assignments: "تکالیف", calendar: "تقویم", announcements: "اطلاعیه‌ها", settings: "تنظیمات" },
    section: "فضای کاری", today: "امروز", upcoming: "به‌زودی", quick: "دسترسی سریع",
    emptyTitle: "هنوز داده‌ای اینجا نیست",
    emptyBody: "بعد از اتصال امن حساب دانشگاه و همگام‌سازی، اطلاعات این بخش نمایش داده می‌شود.",
    status: "نسخه در حال توسعه", statusBody: "این محیط به حساب یا اطلاعات واقعی دانشگاه متصل نیست.",
    language: "English", theme: "تغییر پوسته", menu: "باز کردن منو", close: "بستن منو",
    pageDescriptions: { overview: "نمایی روشن از کارهای دانشگاهی پیش رو.", courses: "درس‌ها و اطلاعات هر درس در یک نمای یکپارچه.", assignments: "تکالیف، مهلت‌ها و وضعیت انجام کارها.", calendar: "برنامه کلاس‌ها، امتحان‌ها و رویدادهای شخصی.", announcements: "اطلاعیه‌های دانشگاه و درس‌ها.", settings: "تنظیمات تجربه کاربری و ترجیحات حساب." },
    quickItems: ["مرور درس‌ها", "بررسی تکالیف", "برنامه‌ریزی هفته"], footer: "UImate · همراه زندگی دانشگاهی"
  },
  en: {
    dir: "ltr" as const, lang: "en", brand: "UImate", workspace: "University workspace",
    greeting: "Start your day with a clearer view.", subtitle: "A calmer, more organized space for university life.",
    nav: { overview: "Overview", courses: "Courses", assignments: "Assignments", calendar: "Calendar", announcements: "Announcements", settings: "Settings" },
    section: "Workspace", today: "Today", upcoming: "Coming up", quick: "Quick access",
    emptyTitle: "Nothing here yet",
    emptyBody: "Your information will appear after your university account is securely connected and synced.",
    status: "In development", statusBody: "This environment is not connected to an account or live university data.",
    language: "فارسی", theme: "Toggle theme", menu: "Open navigation", close: "Close navigation",
    pageDescriptions: { overview: "A calm overview of what matters in your academic day.", courses: "Your courses and their details in one place.", assignments: "Assignments, due dates, and completion status.", calendar: "Classes, exams, and personal events.", announcements: "University and course announcements.", settings: "Experience preferences and account settings." },
    quickItems: ["Review courses", "Check assignments", "Plan the week"], footer: "UImate · Your university life companion"
  }
};

const icons: Record<Page, string> = { overview: "⌂", courses: "▤", assignments: "✓", calendar: "▦", announcements: "◉", settings: "⚙" };

export default function App() {
  const [locale, setLocale] = useState<Locale>("fa");
  const [page, setPage] = useState<Page>("overview");
  const [mobileOpen, setMobileOpen] = useState(false);
  const [dark, setDark] = useState(false);
  const t = copy[locale];

  useEffect(() => {
    document.documentElement.lang = t.lang;
    document.documentElement.dir = t.dir;
    document.documentElement.dataset.theme = dark ? "dark" : "light";
  }, [t.lang, t.dir, dark]);

  const navigate = (next: Page) => { setPage(next); setMobileOpen(false); };
  const keys = Object.keys(t.nav) as Page[];

  return (
    <div className="app-frame" dir={t.dir}>
      {mobileOpen && <button className="scrim" aria-label={t.close} onClick={() => setMobileOpen(false)} />}
      <aside className={"sidebar" + (mobileOpen ? " sidebar-open" : "")} aria-label={t.section}>
        <a className="brand" href="#home" onClick={(e) => { e.preventDefault(); navigate("overview"); }}>
          <span className="brand-symbol" aria-hidden="true">u</span><span>{t.brand}</span>
        </a>
        <div className="workspace-label">{t.section}</div>
        <nav className="primary-nav" aria-label={t.workspace}>
          {keys.map((key) => (
            <button className={"nav-item" + (page === key ? " is-active" : "")} key={key} type="button" aria-current={page === key ? "page" : undefined} onClick={() => navigate(key)}>
              <span className="nav-icon" aria-hidden="true">{icons[key]}</span><span>{t.nav[key]}</span>
            </button>
          ))}
        </nav>
        <div className="sidebar-bottom">
          <div className="build-status"><span className="status-dot" />{t.status}</div><p>{t.statusBody}</p>
        </div>
      </aside>

      <main className="main-panel">
        <header className="app-header">
          <div className="header-leading">
            <button className="icon-button mobile-menu" type="button" aria-label={mobileOpen ? t.close : t.menu} aria-expanded={mobileOpen} onClick={() => setMobileOpen(!mobileOpen)}>☰</button>
            <div className="breadcrumb"><span>{t.workspace}</span><span aria-hidden="true">/</span><strong>{t.nav[page]}</strong></div>
          </div>
          <div className="header-actions">
            <button className="quiet-button" type="button" onClick={() => setLocale(locale === "fa" ? "en" : "fa")}>{t.language}</button>
            <button className="icon-button" type="button" aria-label={t.theme} onClick={() => setDark(!dark)}>{dark ? "☼" : "◐"}</button>
            <div className="avatar" aria-label="UImate">U</div>
          </div>
        </header>

        <div className="content-wrap">
          <section className="welcome-block" aria-labelledby="page-title">
            <div>
              <div className="eyebrow"><span className="eyebrow-line" />{t.workspace}</div>
              <h1 id="page-title">{page === "overview" ? t.greeting : t.nav[page]}</h1>
              <p className="page-subtitle">{page === "overview" ? t.subtitle : t.pageDescriptions[page]}</p>
            </div>
            <div className="date-chip"><span aria-hidden="true">◷</span>{t.today}</div>
          </section>

          {page === "overview" ? (
            <section className="dashboard-grid" aria-label={t.workspace}>
              <article className="welcome-card">
                <div className="welcome-card-copy"><span className="card-kicker">UIMATE / DAILY SPACE</span>
                  <h2>{locale === "fa" ? "یک قدم در هر زمان." : "One step at a time."}</h2>
                  <p>{locale === "fa" ? "وقتی داده‌های دانشگاهت متصل شوند، برنامه امروز و مهم‌ترین کارها اینجا کنار هم قرار می‌گیرند." : "Once your university data is connected, today's plan and priorities will come together here."}</p>
                </div>
                <div className="orbital-art" aria-hidden="true"><span /><i /><b>u</b></div>
              </article>
              <article className="surface-card">
                <div className="card-heading"><h2>{t.upcoming}</h2><span className="muted-count">—</span></div>
                <div className="empty-state compact"><span className="empty-icon" aria-hidden="true">◷</span><strong>{t.emptyTitle}</strong><p>{t.emptyBody}</p></div>
              </article>
              <article className="surface-card quick-card">
                <div className="card-heading"><h2>{t.quick}</h2><span className="card-spark" aria-hidden="true">✳</span></div>
                <div className="quick-list">{t.quickItems.map((item, index) => <div className="quick-row" key={item}><span className="quick-number">0{index + 1}</span><span>{item}</span><span aria-hidden="true">↗</span></div>)}</div>
                <p className="quick-note">{t.emptyBody}</p>
              </article>
              <article className="surface-card empty-wide">
                <div className="card-heading"><h2>{t.nav.announcements}</h2><span className="muted-count">—</span></div>
                <div className="empty-state horizontal"><span className="empty-icon" aria-hidden="true">◉</span><div><strong>{t.emptyTitle}</strong><p>{t.emptyBody}</p></div></div>
              </article>
            </section>
          ) : (
            <section className="surface-card page-empty"><div className="empty-state"><span className="empty-icon large" aria-hidden="true">{icons[page]}</span><strong>{t.emptyTitle}</strong><p>{t.emptyBody}</p></div></section>
          )}
          <footer className="page-footer"><span>{t.footer}</span><span>2027</span></footer>
        </div>
      </main>
    </div>
  );
}
