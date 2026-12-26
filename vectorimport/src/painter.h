#ifndef VECTORIMPORT_PAINTER_H
#define VECTORIMPORT_PAINTER_H

#include "text.h"

#include <librevenge/librevenge.h>

#include <cstdint>
#include <functional>
#include <set>
#include <string>
#include <vector>

namespace vectorimport
{

struct Page
{
  double width = 0;
  double height = 0;
  bool drawn = false;
};

class Painter : public librevenge::RVNGDrawingInterface
{
public:
  Painter(uint64_t pageLimit, uint64_t byteLimit, std::function<void()> atPageLimit);

  std::vector<std::string> svg() const;
  const std::vector<Page> &pages() const { return m_pages; }
  const std::vector<std::string> &warnings() const { return m_warnings; }
  const std::set<std::string> &fonts() const { return m_fonts; }

  void startDocument(const librevenge::RVNGPropertyList &p) override { m_svg.startDocument(p); }
  void endDocument() override { m_svg.endDocument(); }
  void setDocumentMetaData(const librevenge::RVNGPropertyList &p) override { m_svg.setDocumentMetaData(p); }
  void defineEmbeddedFont(const librevenge::RVNGPropertyList &p) override { m_svg.defineEmbeddedFont(p); }
  void startPage(const librevenge::RVNGPropertyList &p) override;
  void endPage() override;
  void startMasterPage(const librevenge::RVNGPropertyList &p) override { m_svg.startMasterPage(p); }
  void endMasterPage() override { m_svg.endMasterPage(); }
  void setStyle(const librevenge::RVNGPropertyList &p) override { m_svg.setStyle(p); }
  void startLayer(const librevenge::RVNGPropertyList &p) override { m_svg.startLayer(p); }
  void endLayer() override { m_svg.endLayer(); }
  void startEmbeddedGraphics(const librevenge::RVNGPropertyList &p) override { m_svg.startEmbeddedGraphics(p); }
  void endEmbeddedGraphics() override { m_svg.endEmbeddedGraphics(); }
  void openGroup(const librevenge::RVNGPropertyList &p) override { m_svg.openGroup(p); }
  void closeGroup() override { m_svg.closeGroup(); }
  void drawRectangle(const librevenge::RVNGPropertyList &p) override { drawn(); m_svg.drawRectangle(p); }
  void drawEllipse(const librevenge::RVNGPropertyList &p) override { drawn(); m_svg.drawEllipse(p); }
  void drawPolygon(const librevenge::RVNGPropertyList &p) override { drawn(); m_svg.drawPolygon(p); }
  void drawPolyline(const librevenge::RVNGPropertyList &p) override { drawn(); m_svg.drawPolyline(p); }
  void drawPath(const librevenge::RVNGPropertyList &p) override { drawn(); m_svg.drawPath(p); }
  void drawGraphicObject(const librevenge::RVNGPropertyList &p) override;
  void drawConnector(const librevenge::RVNGPropertyList &p) override { drawn(); m_svg.drawConnector(p); }
  void startTextObject(const librevenge::RVNGPropertyList &p) override { m_inText = true; m_text.start(p); }
  void endTextObject() override;
  void startTableObject(const librevenge::RVNGPropertyList &p) override { drawn(); m_svg.startTableObject(p); }
  void openTableRow(const librevenge::RVNGPropertyList &p) override { m_svg.openTableRow(p); }
  void closeTableRow() override { m_svg.closeTableRow(); }
  void openTableCell(const librevenge::RVNGPropertyList &p) override { m_svg.openTableCell(p); }
  void closeTableCell() override { m_svg.closeTableCell(); }
  void insertCoveredTableCell(const librevenge::RVNGPropertyList &p) override { m_svg.insertCoveredTableCell(p); }
  void endTableObject() override { m_svg.endTableObject(); }
  void insertTab() override { insert("\t"); }
  void insertSpace() override { insert(" "); }
  void insertText(const librevenge::RVNGString &text) override { insert(text.cstr()); }
  void insertLineBreak() override { insert("\n"); }
  void insertField(const librevenge::RVNGPropertyList &p) override { m_svg.insertField(p); }
  void openOrderedListLevel(const librevenge::RVNGPropertyList &p) override { m_svg.openOrderedListLevel(p); }
  void openUnorderedListLevel(const librevenge::RVNGPropertyList &p) override { m_svg.openUnorderedListLevel(p); }
  void closeOrderedListLevel() override { m_svg.closeOrderedListLevel(); }
  void closeUnorderedListLevel() override { m_svg.closeUnorderedListLevel(); }
  void openListElement(const librevenge::RVNGPropertyList &p) override { m_svg.openListElement(p); }
  void closeListElement() override { m_svg.closeListElement(); }
  void defineParagraphStyle(const librevenge::RVNGPropertyList &p) override { m_svg.defineParagraphStyle(p); }
  void openParagraph(const librevenge::RVNGPropertyList &p) override;
  void closeParagraph() override { m_svg.closeParagraph(); }
  void defineCharacterStyle(const librevenge::RVNGPropertyList &p) override { m_svg.defineCharacterStyle(p); }
  void openSpan(const librevenge::RVNGPropertyList &p) override;
  void closeSpan() override;
  void openLink(const librevenge::RVNGPropertyList &p) override { m_svg.openLink(p); }
  void closeLink() override { m_svg.closeLink(); }

private:
  void drawn();
  void insert(const std::string &text);
  void place(const std::string &markup);
  void warn(const std::string &text);
  std::string pageName() const;

  uint64_t m_pageLimit;
  uint64_t m_byteLimit;
  uint64_t m_bytes = 0;
  std::function<void()> m_atPageLimit;
  librevenge::RVNGStringVector m_out;
  librevenge::RVNGSVGDrawingGenerator m_svg;
  std::vector<Page> m_pages;
  std::vector<std::string> m_warnings;
  std::set<std::string> m_fonts;
  std::vector<std::string> m_placed;
  TextBlock m_text;
  bool m_inText = false;
  bool m_open = false;
};

}

#endif
