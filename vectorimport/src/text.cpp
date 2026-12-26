#include "text.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>

namespace vectorimport
{

namespace
{

const double SPACE = 0.278;
const double ASCENT = 0.9;

double real(const librevenge::RVNGProperty *property, double otherwise)
{
  if (!property)
    return otherwise;
  const double value = property->getDouble();
  return std::isfinite(value) && std::fabs(value) < 1e6 ? value : otherwise;
}

std::string word(const librevenge::RVNGProperty *property)
{
  return property ? std::string(property->getStr().cstr()) : std::string();
}

double widthOf(unsigned code)
{
  if (code < 0x80 && std::strchr("iljtfI.,:;'|!()[] ", (int)code))
    return 0.28;
  if (code < 0x80 && std::strchr("mwMW@%", (int)code))
    return 0.85;
  if (code >= 'A' && code <= 'Z')
    return 0.68;
  return code >= 0x1100 && !(code >= 0x1e00 && code < 0x2e80) ? 1 : 0.55;
}

unsigned next(const std::string &text, size_t &at)
{
  const unsigned char first = (unsigned char)text[at++];
  if (first < 0x80)
    return first;
  int more = first >= 0xf0 ? 3 : first >= 0xe0 ? 2 : first >= 0xc0 ? 1 : 0;
  unsigned code = first & (0x3f >> more);
  while (more-- && at < text.size() && ((unsigned char)text[at] & 0xc0) == 0x80)
    code = (code << 6) | ((unsigned char)text[at++] & 0x3f);
  return code;
}

}

double inches(const librevenge::RVNGProperty *property)
{
  if (!property)
    return 0;
  const double value = property->getDouble();
  switch (property->getUnit())
  {
  case librevenge::RVNG_POINT:
    return value / 72;
  case librevenge::RVNG_TWIP:
    return value / 1440;
  default:
    return value;
  }
}

std::string decimal(double value)
{
  if (!std::isfinite(value) || std::fabs(value) > 1e9)
    return "0";
  char text[64];
  std::snprintf(text, sizeof(text), "%.4f", value);
  std::string out(text);
  out.erase(out.find_last_not_of('0') + 1);
  if (out.back() == '.')
    out.pop_back();
  return out == "-0" ? "0" : out;
}

std::string escaped(const std::string &text)
{
  return librevenge::RVNGString::escapeXML(text.c_str()).cstr();
}

std::string pathData(const librevenge::RVNGPropertyListVector &path)
{
  std::string out;
  for (unsigned long i = 0; i < path.count(); ++i)
  {
    const librevenge::RVNGPropertyList &step = path[i];
    const std::string action = word(step["librevenge:path-action"]);
    const auto point = [&](const char *x, const char *y) { return decimal(72 * inches(step[x])) + "," + decimal(72 * inches(step[y])); };
    if (action == "M" || action == "L")
      out += action + point("svg:x", "svg:y");
    else if (action == "C")
      out += "C" + point("svg:x1", "svg:y1") + " " + point("svg:x2", "svg:y2") + " " + point("svg:x", "svg:y");
    else if (action == "Q")
      out += "Q" + point("svg:x1", "svg:y1") + " " + point("svg:x", "svg:y");
    else if (action == "A")
      out += "A" + point("svg:rx", "svg:ry") + " " + decimal(real(step["librevenge:rotate"], 0)) + " " + (real(step["librevenge:large-arc"], 0) != 0 ? "1" : "0") + ","
        + (real(step["librevenge:sweep"], 0) != 0 ? "1" : "0") + " " + point("svg:x", "svg:y");
    else if (action == "Z")
      out += "Z";
  }
  return out;
}

void TextBlock::start(const librevenge::RVNGPropertyList &frame)
{
  *this = TextBlock();
  m_x = 72 * inches(frame["svg:x"]);
  m_y = 72 * inches(frame["svg:y"]);
  m_width = 72 * inches(frame["svg:width"]);
  m_height = 72 * inches(frame["svg:height"]);
  m_angle = std::fmod(real(frame["librevenge:rotate"], 0), 360);
}

void TextBlock::openParagraph(const librevenge::RVNGPropertyList &p)
{
  Paragraph paragraph;
  paragraph.align = word(p["fo:text-align"]);
  if (const librevenge::RVNGProperty *height = p["fo:line-height"])
  {
    if (height->getUnit() == librevenge::RVNG_PERCENT)
      paragraph.lineShare = std::max(0.0, real(height, 1));
    else
      paragraph.linePoints = std::max(0.0, 72 * inches(height));
  }
  if (const librevenge::RVNGProperty *before = p["fo:margin-top"])
  {
    if (before->getUnit() == librevenge::RVNG_PERCENT)
      paragraph.beforeShare = std::max(0.0, real(before, 0));
    else
      paragraph.beforePoints = std::max(0.0, 72 * inches(before));
  }
  m_paragraphs.push_back(paragraph);
}

void TextBlock::openSpan(const librevenge::RVNGPropertyList &p)
{
  if (m_paragraphs.empty())
    m_paragraphs.push_back(Paragraph());
  Span span;
  span.size = std::min(20000.0, std::max(0.0, real(p["fo:font-size"], 12)));
  span.letterSpacing = real(p["libcdr:letter-spacing"], 0) * SPACE;
  span.wordSpacing = (real(p["libcdr:word-spacing"], 1) - 1) * SPACE;
  span.shiftX = real(p["libcdr:shift-x"], 0);
  span.shiftY = real(p["libcdr:shift-y"], 0);
  span.turn = real(p["libcdr:rotate"], 0);
  span.stretch = real(p["style:text-scale"], 1);
  if (!(span.stretch > 0.01 && span.stretch < 100))
    span.stretch = 1;
  span.font = word(p["style:font-name"]);
  if (!span.font.empty())
    span.attributes += " font-family=\"" + escaped(span.font) + "\"";
  span.attributes += " font-size=\"" + decimal(span.size) + "\"";
  if (p["fo:font-weight"])
    span.attributes += " font-weight=\"" + escaped(word(p["fo:font-weight"])) + "\"";
  if (p["fo:font-style"])
    span.attributes += " font-style=\"" + escaped(word(p["fo:font-style"])) + "\"";
  if (word(p["draw:fill"]) == "none")
    span.attributes += " fill=\"none\"";
  else if (p["fo:color"])
    span.attributes += " fill=\"" + escaped(word(p["fo:color"])) + "\"";
  if (word(p["draw:stroke"]) == "solid" && p["svg:stroke-color"])
    span.attributes += " stroke=\"" + escaped(word(p["svg:stroke-color"])) + "\" stroke-width=\"" + decimal(std::max(0.2, 72 * inches(p["svg:stroke-width"]))) + "\"";
  if (span.letterSpacing != 0)
    span.attributes += " letter-spacing=\"" + decimal(span.letterSpacing * span.size) + "\"";
  if (span.wordSpacing != 0)
    span.attributes += " word-spacing=\"" + decimal(span.wordSpacing * span.size) + "\"";
  m_paragraphs.back().spans.push_back(span);
}

void TextBlock::insert(const std::string &text)
{
  if (m_paragraphs.empty() || m_paragraphs.back().spans.empty())
    openSpan(librevenge::RVNGPropertyList());
  m_paragraphs.back().spans.back().text += text;
}

std::vector<TextBlock::Line> TextBlock::lines(const Paragraph &paragraph) const
{
  std::vector<Line> out(1);
  double used = 0;
  size_t breakSpan = 0, breakAt = 0;
  bool canBreak = false;
  for (const Span &source : paragraph.spans)
  {
    out.back().push_back(source);
    out.back().back().text.clear();
    for (size_t at = 0; at < source.text.size();)
    {
      const size_t from = at;
      const unsigned code = next(source.text, at);
      if (code == '\n')
      {
        out.push_back(Line(1, source));
        out.back().back().text.clear();
        used = 0;
        canBreak = false;
        continue;
      }
      out.back().back().text.append(source.text, from, at - from);
      if (!framed())
        continue;
      used += source.size * source.stretch * (widthOf(code) + source.letterSpacing + (code == ' ' ? source.wordSpacing : 0));
      if (code == ' ')
      {
        breakSpan = out.back().size() - 1;
        breakAt = out.back().back().text.size();
        canBreak = true;
      }
      else if (used > m_width && canBreak)
      {
        Line &full = out.back();
        Line rest(full.begin() + (long)breakSpan, full.end());
        rest[0].text.erase(0, breakAt);
        full.resize(breakSpan + 1);
        full.back().text.erase(breakAt);
        used = 0;
        for (const Span &moved : rest)
          for (size_t i = 0; i < moved.text.size();)
            used += moved.size * moved.stretch * (widthOf(next(moved.text, i)) + moved.letterSpacing);
        out.push_back(rest);
        canBreak = false;
      }
    }
  }
  return out;
}

std::string TextBlock::svg() const
{
  std::string body;
  std::string align = m_paragraphs.empty() ? "" : m_paragraphs[0].align;
  const std::string anchor = align == "center" ? "middle" : align == "end" ? "end" : "start";
  const double x = !framed() || anchor == "start" ? m_x : anchor == "middle" ? m_x + m_width / 2 : m_x + m_width;
  double stretch = 1;
  double y = m_y;
  bool first = true;
  for (const Paragraph &paragraph : m_paragraphs)
  {
    bool opening = true;
    for (const Line &line : lines(paragraph))
    {
      double size = 0;
      for (const Span &span : line)
        size = std::max(size, span.size);
      if (size <= 0)
        size = 12;
      if (first)
      {
        if (!line.empty())
          stretch = line[0].stretch;
        if (framed())
          y += ASCENT * size;
      }
      else
        y += paragraph.linePoints > 0 ? paragraph.linePoints
          : opening && framed() && paragraph.beforePoints > 0 ? paragraph.beforePoints + size * paragraph.lineShare
          : opening && framed() && paragraph.beforeShare > 0 ? size * std::max(paragraph.beforeShare, paragraph.lineShare)
          : size * paragraph.lineShare;
      first = opening = false;
      std::string spans;
      double movedX = 0, movedY = 0;
      for (const Span &span : line)
      {
        if (span.text.empty())
          continue;
        const double toX = span.shiftX * span.size, toY = -span.shiftY * span.size;
        spans += "<tspan" + span.attributes;
        if (std::fabs(toX - movedX) > 1e-6)
          spans += " dx=\"" + decimal(toX - movedX) + "\"";
        if (std::fabs(toY - movedY) > 1e-6)
          spans += " dy=\"" + decimal(toY - movedY) + "\"";
        if (span.turn != 0)
          spans += " rotate=\"" + decimal(-span.turn) + "\"";
        movedX = toX;
        movedY = toY;
        spans += ">" + escaped(span.text) + "</tspan>";
      }
      if (!spans.empty())
        body += "<tspan x=\"" + decimal(x) + "\" y=\"" + decimal(y) + "\">" + spans + "</tspan>";
    }
  }
  if (body.empty())
    return "";
  std::string transform;
  if (m_angle != 0)
    transform = "rotate(" + decimal(m_angle) + " " + decimal(m_x + m_width / 2) + " " + decimal(m_y + m_height / 2) + ")";
  if (std::fabs(stretch - 1) > 1e-4)
    transform += std::string(transform.empty() ? "" : " ") + "matrix(" + decimal(stretch) + " 0 0 1 " + decimal(x * (1 - stretch)) + " 0)";
  std::string out = "<text xml:space=\"preserve\" x=\"" + decimal(x) + "\" y=\"" + decimal(framed() ? m_y + ASCENT * m_paragraphs[0].spans[0].size : m_y) + "\"";
  if (anchor != "start")
    out += " text-anchor=\"" + anchor + "\"";
  if (!transform.empty())
    out += " transform=\"" + transform + "\"";
  return out + ">" + body + "</text>\n";
}

}
