#include "painter.h"

#include "confine.h"

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <cstring>

namespace vectorimport
{

namespace
{

const double A4_WIDTH = 210 / 25.4;
const double A4_HEIGHT = 297 / 25.4;
const double LONGEST_SIDE = 100000;
const char TOO_MUCH[] = "The drawing is larger than the output limit allows.";

bool usable(double side)
{
  return std::isfinite(side) && side > 0 && side <= LONGEST_SIDE;
}

std::string withoutControls(const char *text)
{
  std::string out;
  const size_t length = std::strlen(text);
  out.reserve(length);
  for (size_t i = 0; i < length; ++i)
  {
    const unsigned char c = (unsigned char)text[i];
    if (c < 0x20 && c != '\t' && c != '\n' && c != '\r')
      continue;
    if (c == 0xef && i + 2 < length && (unsigned char)text[i + 1] == 0xbf && (unsigned char)text[i + 2] >= 0xbe)
    {
      i += 2;
      continue;
    }
    out += (char)c;
  }
  return out;
}

const char MARK_START[] = "<text x=\"0.0000\" y=\"0.0000\">\nvectorimport:";
const char MARK_END[] = ":</text>\n";

}

Painter::Painter(uint64_t pageLimit, uint64_t byteLimit, std::function<void()> atPageLimit)
  : m_pageLimit(pageLimit), m_byteLimit(byteLimit), m_atPageLimit(std::move(atPageLimit)), m_out(), m_svg(m_out, ""), m_pages(), m_warnings(), m_fonts(), m_placed(), m_text()
{
}

std::vector<std::string> Painter::svg() const
{
  std::vector<std::string> out;
  for (unsigned long i = 0; i < m_out.size(); ++i)
  {
    const std::string page(m_out[i].cstr());
    std::string whole("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    size_t from = 0;
    for (size_t mark = page.find(MARK_START); mark != std::string::npos; mark = page.find(MARK_START, from))
    {
      whole.append(page, from, mark - from);
      const size_t number = mark + sizeof(MARK_START) - 1;
      const size_t end = page.find(MARK_END, number);
      if (end == std::string::npos)
        break;
      const size_t index = (size_t)std::strtoul(page.c_str() + number, nullptr, 10);
      if (index < m_placed.size())
        whole += m_placed[index];
      from = end + sizeof(MARK_END) - 1;
    }
    whole.append(page, from, std::string::npos);
    out.push_back(withoutControls(whole.c_str()));
  }
  return out;
}

std::string Painter::pageName() const
{
  return "page " + std::to_string(std::max<size_t>(m_pages.size(), 1));
}

void Painter::warn(const std::string &text)
{
  if (m_warnings.size() < 200 && std::find(m_warnings.begin(), m_warnings.end(), text) == m_warnings.end())
    m_warnings.push_back(text);
}

void Painter::drawn()
{
  if (!m_pages.empty())
    m_pages.back().drawn = true;
}

void Painter::startPage(const librevenge::RVNGPropertyList &p)
{
  if (m_pages.size() >= m_pageLimit)
  {
    warn("The file has more pages than the page limit of " + std::to_string(m_pageLimit) + "; the rest were left out.");
    m_atPageLimit();
  }
  Page page;
  page.width = inches(p["svg:width"]);
  page.height = inches(p["svg:height"]);
  librevenge::RVNGPropertyList list(p);
  if (!usable(page.width) || !usable(page.height))
  {
    page.width = A4_WIDTH;
    page.height = A4_HEIGHT;
    list.insert("svg:width", page.width);
    list.insert("svg:height", page.height);
    m_pages.push_back(page);
    warn("The size of " + pageName() + " could not be read; A4 was used.");
  }
  else
    m_pages.push_back(page);
  m_open = true;
  m_svg.startPage(list);
}

void Painter::endPage()
{
  if (!m_open)
    return;
  m_open = false;
  m_svg.endPage();
  if (m_out.size())
    m_bytes += std::strlen(m_out[m_out.size() - 1].cstr());
  if (m_bytes > m_byteLimit)
    fail(OVER_LIMIT, TOO_MUCH);
  if (!m_pages.back().drawn)
    warn("Nothing was found on " + pageName() + ".");
}

void Painter::drawGraphicObject(const librevenge::RVNGPropertyList &p)
{
  drawn();
  if (p["librevenge:mime-type"] && !std::strcmp(p["librevenge:mime-type"]->getStr().cstr(), "image/vnd.adobe.photoshop"))
    warn("A picture on " + pageName() + " is in the PSD format, which an SVG viewer may not show.");
  const librevenge::RVNGPropertyListVector *clip = p.child("libcdr:clip-path");
  const std::string data = clip ? pathData(*clip) : "";
  if (!data.empty())
  {
    const std::string id = "clip" + std::to_string(m_placed.size());
    place("<defs><clipPath id=\"" + id + "\"><path d=\"" + data + "\"/></clipPath></defs>\n<g clip-path=\"url(#" + id + ")\">\n");
  }
  m_svg.drawGraphicObject(p);
  if (!data.empty())
    place("</g>\n");
}

void Painter::place(const std::string &markup)
{
  m_placed.push_back(markup);
  m_bytes += markup.size();
  m_svg.startTextObject(librevenge::RVNGPropertyList());
  m_svg.insertText(("vectorimport:" + std::to_string(m_placed.size() - 1) + ":").c_str());
  m_svg.endTextObject();
}

void Painter::insert(const std::string &text)
{
  if (m_inText)
    m_text.insert(text);
  else
    m_svg.insertText(text.c_str());
}

void Painter::openParagraph(const librevenge::RVNGPropertyList &p)
{
  if (m_inText)
    m_text.openParagraph(p);
  else
    m_svg.openParagraph(p);
}

void Painter::openSpan(const librevenge::RVNGPropertyList &p)
{
  if (p["style:font-name"] && m_fonts.size() < 500)
    m_fonts.insert(withoutControls(p["style:font-name"]->getStr().cstr()));
  if (m_inText)
    m_text.openSpan(p);
  else
    m_svg.openSpan(p);
}

void Painter::closeSpan()
{
  if (!m_inText)
    m_svg.closeSpan();
}

void Painter::endTextObject()
{
  if (!m_inText)
    return;
  m_inText = false;
  const std::string markup = m_text.svg();
  if (markup.empty())
    return;
  drawn();
  if (m_text.framed())
    warn("The lines of a text frame on " + pageName() + " may break in other places than in the original.");
  place(markup);
}

}
