#ifndef VECTORIMPORT_TEXT_H
#define VECTORIMPORT_TEXT_H

#include <librevenge/librevenge.h>

#include <string>
#include <vector>

namespace vectorimport
{

double inches(const librevenge::RVNGProperty *property);
std::string decimal(double value);
std::string escaped(const std::string &text);
std::string pathData(const librevenge::RVNGPropertyListVector &path);

class TextBlock
{
public:
  void start(const librevenge::RVNGPropertyList &frame);
  void openParagraph(const librevenge::RVNGPropertyList &p);
  void openSpan(const librevenge::RVNGPropertyList &p);
  void insert(const std::string &text);
  std::string svg() const;
  bool framed() const { return m_height > 0 && m_width > 0; }

private:
  struct Span
  {
    std::string font;
    std::string attributes;
    double size = 12;
    double letterSpacing = 0;
    double wordSpacing = 0;
    double shiftX = 0;
    double shiftY = 0;
    double turn = 0;
    double stretch = 1;
    std::string text;
  };
  struct Paragraph
  {
    std::string align;
    double lineShare = 1;
    double linePoints = 0;
    double beforeShare = 0;
    double beforePoints = 0;
    std::vector<Span> spans;
  };
  typedef std::vector<Span> Line;

  std::vector<Line> lines(const Paragraph &paragraph) const;

  double m_x = 0;
  double m_y = 0;
  double m_width = 0;
  double m_height = 0;
  double m_angle = 0;
  std::vector<Paragraph> m_paragraphs;
};

}

#endif
